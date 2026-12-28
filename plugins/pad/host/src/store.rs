//! The Pad's one table (ADR-0004, ADR-0278), forward-only: a row per line, its content in `body`. Every line is
//! published on the `pad` topic: a client has them all and changes them by `pad.put`. What was said in a note
//! (ADR-0299) has a table of its own, a row per time the app told: it's long, and read only when it's opened.

use serde_json::{Value, json};
use wisp_pad_api::{KIND, Line, Said, TOPIC};
use wisp_store::{Col, EntityDef, Migration, Query, Reader, Row, Store, Writer};

pub const OWNER: &str = "pad";

pub const MIGRATIONS: &[Migration] = &[
    Migration::sql(
        1,
        "CREATE TABLE pad_line (id TEXT PRIMARY KEY, project TEXT NOT NULL, task_id TEXT, body TEXT NOT NULL) STRICT;
     CREATE INDEX pad_line_project ON pad_line(project);
     CREATE INDEX pad_line_task ON pad_line(task_id);",
    ),
    Migration::sql(
        2,
        "CREATE TABLE pad_said (id TEXT PRIMARY KEY, line TEXT NOT NULL, at INTEGER NOT NULL, body TEXT NOT NULL) STRICT;
     CREATE INDEX pad_said_line ON pad_said(line);",
    ),
];

const SAID: &str = "pad_said";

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

pub const HEARD: EntityDef = EntityDef {
    kind: SAID,
    table: "pad_said",
    key: "id",
    columns: &[("id", Col::Text), ("line", Col::Text), ("at", Col::Int), ("body", Col::Text)],
    json_columns: &["body"],
    parent: None,
    seq: None,
    // no client follows it: `pad.said` reads it
    topics: |_| vec!["plugin:wisp.pad:said".to_owned()],
};

pub fn install(store: &Store) -> wisp_store::Result<()> {
    store.migrate(OWNER, MIGRATIONS)?;
    store.define_entity(LINES)?;
    store.define_entity(HEARD)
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

fn said_of(rows: &[Row]) -> Vec<Said> {
    let body = |r: &Row| serde_json::from_value::<Vec<Said>>(r.get("body")?.clone()).ok();
    rows.iter().filter_map(body).flatten().collect()
}

fn of_line(line: &str) -> Query {
    Query::new().eq("line", line).asc("at").asc("id")
}

pub fn said_more(w: &mut Writer<'_>, line: &str, said: &[Said]) -> wisp_store::Result<()> {
    for some in said.chunks(wisp_pad_api::HEAR_MAX) {
        let row = json!({ "id": wisp_kernel::ids::uuid7(), "line": line, "at": some[0].at, "body": some });
        let Value::Object(row) = row else { return Ok(()) };
        w.upsert(SAID, row)?;
    }
    Ok(())
}

pub fn said_in(w: &Writer<'_>, line: &str) -> wisp_store::Result<Vec<Said>> {
    Ok(said_of(&w.query(SAID, &of_line(line))?))
}

pub fn said_none(w: &mut Writer<'_>, line: &str) -> wisp_store::Result<()> {
    for r in w.query(SAID, &of_line(line))? {
        if let Some(id) = r.get("id").and_then(Value::as_str) {
            w.del(SAID, id.to_owned())?;
        }
    }
    Ok(())
}

pub fn note(r: &Reader<'_>, id: &str) -> wisp_store::Result<Option<(Line, Vec<Said>)>> {
    let Some(l) = r.get(KIND, id.to_owned())?.as_ref().and_then(line_of) else { return Ok(None) };
    Ok(Some((l, said_of(&r.query(SAID, &of_line(id))?))))
}
