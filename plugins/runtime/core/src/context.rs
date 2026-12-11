//! What went into a task's first request (ADR-0208): the pieces of `ext["wisp.runtime"].context`, merged as they come
//! in. wisp writes what it knows at the start (instruction files, skill folders, the MCP servers it passed), the
//! harness adds what its CLI said (Claude's init: tools, MCP servers with their status, skills, agents), a context
//! probe adds exact tokens (Claude's `/context`), and the first answer's usage adds the request's total.
//!
//! The shape, camelCase, every field optional: `total` (input tokens of the first request), `window`, `model`,
//! `version`, `mode`, `categories [{id, label, tokens}]`, `deferred` (tool schemas kept out of the request until
//! searched), `files [{path, kind?, tokens?, approx?}]`, `mcp [{name, status?, tools?, tokens?}]`,
//! `skills [{name, source?, tokens?}]`, `agents [{name, source?, tokens?}]`, `tools [name]`.

use serde_json::{Map, Value};

/// The lists merged item by item, and the field that names an item.
const KEYED: [(&str, &str); 4] = [("files", "path"), ("mcp", "name"), ("skills", "name"), ("agents", "name")];

/// Most items a list keeps: a machine with hundreds of skills still writes a small row.
pub const MAX_ITEMS: usize = 400;

/// An MCP server's name as both of Claude's lists say it: init's `claude.ai Claude Docs` is `/context`'s
/// `claude_ai_Claude_Docs`.
fn norm(list: &str, name: &str) -> String {
    if list == "mcp" {
        name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect()
    } else {
        name.to_owned()
    }
}

/// `patch` into `into` (an object; anything else is replaced by one). Lists of files, MCP servers, skills and agents
/// merge by name: a later item's fields win, and an exact count drops the earlier estimate's `approx`. `total` keeps
/// the first value: it is the first request's. Nulls in `patch` write nothing.
pub fn merge(into: &mut Value, patch: &Value) {
    let Some(p) = patch.as_object() else { return };
    if !into.is_object() {
        *into = Value::Object(Map::new());
    }
    let Some(o) = into.as_object_mut() else { return };
    for (k, v) in p {
        if v.is_null() {
            continue;
        }
        if k == "total" && o.get("total").is_some_and(|t| !t.is_null()) {
            continue;
        }
        if let Some((list, key)) = KEYED.iter().find(|(l, _)| l == k) {
            let mut cur = o.remove(k.as_str()).unwrap_or_else(|| Value::Array(Vec::new()));
            merge_list(&mut cur, v, list, key);
            o.insert(k.clone(), cur);
            continue;
        }
        o.insert(k.clone(), v.clone());
    }
}

fn merge_list(cur: &mut Value, add: &Value, list: &str, key: &str) {
    if !cur.is_array() {
        *cur = Value::Array(Vec::new());
    }
    let (Some(items), Some(add)) = (cur.as_array_mut(), add.as_array()) else { return };
    for a in add {
        let Some(name) = a.get(key).and_then(Value::as_str) else { continue };
        let id = norm(list, name);
        let at = items.iter().position(|i| i.get(key).and_then(Value::as_str).is_some_and(|n| norm(list, n) == id));
        match at {
            Some(i) => {
                let Some(had) = items.get_mut(i).and_then(Value::as_object_mut) else { continue };
                let Some(fields) = a.as_object() else { continue };
                for (f, v) in fields {
                    // the first name stays: init's `claude.ai Claude Docs` reads better than `claude_ai_Claude_Docs`
                    if f == key || v.is_null() {
                        continue;
                    }
                    had.insert(f.clone(), v.clone());
                }
                if fields.contains_key("tokens") && !fields.contains_key("approx") {
                    had.remove("approx");
                }
            }
            None if items.len() < MAX_ITEMS => items.push(a.clone()),
            None => {}
        }
    }
}

/// The first request's input tokens from a usage object (Anthropic's `input_tokens` + cache writes + cache reads).
pub fn total_of(usage: &Value) -> Option<u64> {
    let n = |k: &str| usage.get(k).and_then(Value::as_u64).unwrap_or(0);
    let t = n("input_tokens") + n("cache_creation_input_tokens") + n("cache_read_input_tokens");
    (t > 0).then_some(t)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn lists_merge_by_name_and_an_exact_count_drops_the_estimate() {
        let mut c = json!({});
        merge(
            &mut c,
            &json!({ "files": [{ "path": "/r/CLAUDE.md", "tokens": 200, "approx": true }], "mcp": [{ "name": "wisp", "status": "configured" }] }),
        );
        merge(
            &mut c,
            &json!({ "mcp": [{ "name": "wisp", "status": "connected" }, { "name": "claude.ai Claude Docs", "status": "connected" }] }),
        );
        merge(
            &mut c,
            &json!({ "files": [{ "path": "/r/CLAUDE.md", "tokens": 182 }, { "path": "/r/AGENTS.md", "tokens": 5500 }], "mcp": [{ "name": "claude_ai_Claude_Docs", "tools": 8 }] }),
        );
        assert_eq!(c["files"], json!([{ "path": "/r/CLAUDE.md", "tokens": 182 }, { "path": "/r/AGENTS.md", "tokens": 5500 }]));
        assert_eq!(c["mcp"][0], json!({ "name": "wisp", "status": "connected" }));
        assert_eq!(c["mcp"][1], json!({ "name": "claude.ai Claude Docs", "status": "connected", "tools": 8 }));
    }

    #[test]
    fn the_total_is_the_first_requests_and_nulls_write_nothing() {
        let mut c = json!(null);
        merge(&mut c, &json!({ "total": 25_900, "model": "haiku" }));
        merge(&mut c, &json!({ "total": 40_000, "model": null, "window": 400_000 }));
        assert_eq!(c, json!({ "total": 25_900, "model": "haiku", "window": 400_000 }));
    }

    #[test]
    fn a_list_stops_at_its_cap() {
        let mut c = json!({});
        let many: Vec<Value> = (0..MAX_ITEMS + 50).map(|i| json!({ "name": format!("s{i}") })).collect();
        merge(&mut c, &json!({ "skills": many }));
        assert_eq!(c["skills"].as_array().unwrap().len(), MAX_ITEMS);
    }

    #[test]
    fn a_usage_totals_input_and_both_caches() {
        assert_eq!(
            total_of(&json!({ "input_tokens": 2, "cache_creation_input_tokens": 25_096, "cache_read_input_tokens": 12_036 })),
            Some(37_134)
        );
        assert_eq!(total_of(&json!({})), None);
    }
}
