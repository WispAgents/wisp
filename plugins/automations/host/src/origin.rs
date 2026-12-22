//! `runtime.summary@1`: what started a task when nobody wrote it, on its list row (F-task-13): the trigger that fired, or
//! the task written once and run by hand or on its schedule (a recipe).

use std::collections::BTreeMap;

use serde_json::{Value, json};
use wisp_automations_api::{EXT, Origin, PLUGIN_ID};
use wisp_runtime_api::model::{Session, Turn};
use wisp_runtime_api::points::SummaryField;

pub struct Row;

/// `{ trigger }` or `{ task }`, as the slot has it since the task was made.
fn origin(slot: &Value) -> Option<Origin> {
    ["trigger", "task"].into_iter().find_map(|k| {
        let name = slot.get(k)?.as_str().filter(|n| !n.is_empty())?.to_owned();
        Some(Origin { kind: if k == "task" { "recipe".to_owned() } else { k.to_owned() }, id: name.clone(), name })
    })
}

impl SummaryField for Row {
    fn plugin(&self) -> &str {
        PLUGIN_ID
    }

    fn fields(&self, session: &Session, _: Option<&Turn>, out: &mut BTreeMap<String, Value>) {
        if let Some(o) = session.ext.get(EXT).and_then(origin) {
            out.insert("origin".into(), json!(o));
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::origin;

    #[test]
    fn a_row_says_which_trigger_or_recipe_started_it() {
        let of = |v| origin(&v).map(|o| (o.kind, o.name));
        assert_eq!(of(json!({ "trigger": "nightly", "event": "e1" })), Some(("trigger".into(), "nightly".into())));
        assert_eq!(of(json!({ "task": "Release", "late": true })), Some(("recipe".into(), "Release".into())));
        assert_eq!(of(json!({ "late": true })), None);
    }
}
