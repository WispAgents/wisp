//! wisp.acp's tables (ADR-0004): the rows Settings → Agents reads (`acp_agent`, one per declared agent, never a
//! secret's value) and what it remembers (`acp_memo`: each agent's last test, the registry's last copy).

use serde_json::{Value, json};
use wisp_acp_api::{AgentRow, KIND, TOPIC, TestResult};
use wisp_store::{Col, EntityDef, Migration, Query, Row, Store};

pub const OWNER: &str = "acp";

pub const MIGRATIONS: &[Migration] = &[
    Migration::sql(
        1,
        "CREATE TABLE acp_agent (id TEXT PRIMARY KEY, name TEXT NOT NULL, registry TEXT NOT NULL, command TEXT NOT NULL,
       args TEXT NOT NULL, line TEXT NOT NULL, env TEXT NOT NULL, website TEXT NOT NULL, enabled INTEGER NOT NULL,
       test TEXT, testing INTEGER NOT NULL) STRICT;
     CREATE TABLE acp_memo (id TEXT PRIMARY KEY, body TEXT NOT NULL) STRICT;",
    ),
    // a sign-in under way, or the last one that failed (ADR-0164)
    Migration::sql(2, "ALTER TABLE acp_agent ADD COLUMN signing TEXT;"),
];

fn topics(_: &Row) -> Vec<String> {
    vec![TOPIC.into()]
}

/// The plugin's own memory: no client watches it, but every kind's rows sit on a topic.
pub const MEMO_TOPIC: &str = "plugin:wisp.acp:memo";

fn memo_topics(_: &Row) -> Vec<String> {
    vec![MEMO_TOPIC.into()]
}

pub const AGENT: EntityDef = EntityDef {
    kind: KIND,
    table: "acp_agent",
    key: "id",
    columns: &[
        ("id", Col::Text),
        ("name", Col::Text),
        ("registry", Col::Text),
        ("command", Col::Text),
        ("args", Col::Text),
        ("line", Col::Text),
        ("env", Col::Text),
        ("website", Col::Text),
        ("enabled", Col::Bool),
        ("test", Col::Text),
        ("testing", Col::Bool),
        ("signing", Col::Text),
    ],
    json_columns: &["args", "env", "test", "signing"],
    parent: None,
    seq: None,
    topics,
};

/// The plugin's own memory (its own topic, which no screen reads).
pub const MEMO: EntityDef = EntityDef {
    kind: "acp_memo",
    table: "acp_memo",
    key: "id",
    columns: &[("id", Col::Text), ("body", Col::Text)],
    json_columns: &["body"],
    parent: None,
    seq: None,
    topics: memo_topics,
};

pub fn install(store: &Store) -> wisp_store::Result<()> {
    store.migrate(OWNER, MIGRATIONS)?;
    store.define_entity(AGENT)?;
    store.define_entity(MEMO)
}

pub fn row_of(a: &AgentRow) -> Row {
    let mut row: Row = match serde_json::to_value(a) {
        Ok(Value::Object(o)) => o.into_iter().collect(),
        _ => return Row::new(),
    };
    // a field left out when empty is written as null, so a cleared one (a sign-in that ended) is cleared in the table
    for (c, _) in AGENT.columns {
        row.entry((*c).to_owned()).or_insert(Value::Null);
    }
    row
}

/// The rows Settings → Agents shows: exactly `rows` (others deleted).
pub async fn publish(store: &Store, rows: Vec<AgentRow>) -> wisp_store::Result<()> {
    store
        .write(move |w| {
            let keep: Vec<String> = rows.iter().map(|r| r.id.clone()).collect();
            let had: Vec<String> = w
                .query(AGENT.kind, &Query::new())?
                .into_iter()
                .filter_map(|r| r.get("id").and_then(Value::as_str).map(str::to_owned))
                .collect();
            for id in had.iter().filter(|id| !keep.contains(id)) {
                w.del(AGENT.kind, id)?;
            }
            for r in &rows {
                w.upsert(AGENT.kind, row_of(r))?;
            }
            Ok(())
        })
        .await
}

fn memo_row(id: &str, body: Value) -> Row {
    let mut r = Row::new();
    r.insert("id".into(), json!(id));
    r.insert("body".into(), body);
    r
}

pub async fn put_memo(store: &Store, id: &str, body: Value) -> wisp_store::Result<()> {
    let r = memo_row(id, body);
    store.write(move |w| w.upsert(MEMO.kind, r).map(|_| ())).await
}

pub async fn del_memo(store: &Store, id: &str) -> wisp_store::Result<()> {
    let id = id.to_owned();
    store.write(move |w| w.del(MEMO.kind, &id).map(|_| ())).await
}

pub async fn memo(store: &Store, id: &str) -> Option<Value> {
    let id = id.to_owned();
    store
        .read_async(move |r| {
            Ok(r.query(MEMO.kind, &Query::new())?
                .into_iter()
                .find(|row| row.get("id").and_then(Value::as_str) == Some(id.as_str()))
                .and_then(|row| row.get("body").cloned()))
        })
        .await
        .ok()
        .flatten()
}

pub fn test_key(id: &str) -> String {
    format!("test:{id}")
}

pub async fn test_of(store: &Store, id: &str) -> Option<TestResult> {
    memo(store, &test_key(id)).await.and_then(|v| serde_json::from_value(v).ok())
}

#[cfg(test)]
mod tests {
    use wisp_acp_api::{Signing, TestResult};

    use super::*;

    #[test]
    fn every_field_of_a_full_row_has_a_column() {
        // a field the table doesn't have fails the whole topic's write (a sign-in's `signing` once did)
        let full = AgentRow {
            test: Some(TestResult::default()),
            signing: Some(Signing { error: Some("x".into()), ..Signing::default() }),
            ..AgentRow::default()
        };
        let cols: Vec<&str> = AGENT.columns.iter().map(|(c, _)| *c).collect();
        for k in row_of(&full).keys() {
            assert!(cols.contains(&k.as_str()), "acp_agent has no column {k}");
        }
        // an empty one is still written (null), so clearing it clears the column
        let empty = row_of(&AgentRow::default());
        assert_eq!(empty.get("signing"), Some(&Value::Null));
        assert_eq!(empty.get("test"), Some(&Value::Null));
        let in_sql = format!("{MIGRATIONS:?}");
        for c in &cols {
            assert!(in_sql.contains(c), "no migration makes column {c}");
        }
    }
}
