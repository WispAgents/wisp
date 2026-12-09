//! New task's Sandbox pick in the TUI (ADR-0192 §7), as the app's Run on lists it (mock A): Ctrl-K's `/sandbox` (or
//! `/sandbox` alone in New task's box) lists where a sandbox can go, the wisp Grid when this computer is signed in to
//! one that makes them, then each destination with its state; the one picked is kept, New task names it ("Sandbox ·
//! aws-work"), and `/sandbox …` goes there unless the prompt names its own (`@name …`). With `sandbox.byoc` off there
//! are no destinations and nothing changes.

use serde_json::Value;

use super::palette::{Item, Pick};

/// The grid's own name: never a destination's.
pub const GRID: &str = "grid";

#[derive(Debug, Default, Clone, PartialEq)]
pub struct SandboxPick {
    /// `sandbox.info` has answered
    pub loaded: bool,
    /// this computer is signed in to a grid that makes sandboxes
    pub grid: bool,
    /// `sandbox.dest.list`'s destinations
    pub dests: Vec<Value>,
    pub default: Option<String>,
    /// picked in `/sandbox`; None: the default
    pub picked: Option<String>,
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or_default()
}

/// Why a destination can't take a sandbox now, or None.
fn not_ready(d: &Value) -> Option<&'static str> {
    if d["missing"] == Value::Bool(true) {
        Some("its provider is off")
    } else if d["bootstrappedAt"].is_null() {
        Some("not set up")
    } else {
        None
    }
}

impl SandboxPick {
    /// `sandbox.info` came: whether to ask for the destinations' states too (there are some).
    pub fn info_came(&mut self, v: &Value) -> bool {
        self.loaded = true;
        self.grid = v["enabled"] == Value::Bool(true);
        self.default = v.get("defaultDestination").and_then(Value::as_str).map(str::to_owned);
        let some = v["destinations"].as_array().is_some_and(|d| !d.is_empty());
        if !some {
            self.dests.clear();
        }
        some
    }

    /// `sandbox.dest.list` came.
    pub fn list_came(&mut self, v: &Value) {
        self.dests = v["destinations"].as_array().cloned().unwrap_or_default();
        self.default = v.get("default").and_then(Value::as_str).map(str::to_owned);
    }

    /// Whether a sandbox can go to `name` now.
    fn ok(&self, name: &str) -> bool {
        if name == GRID {
            return self.grid;
        }
        self.dests.iter().any(|d| s(d, "name") == name && not_ready(d).is_none())
    }

    /// Where a sandbox started now goes: the one picked while it can take one, else the default (None: the server's).
    pub fn going_to(&self) -> Option<&str> {
        [self.picked.as_deref(), self.default.as_deref()].into_iter().flatten().find(|n| self.ok(n))
    }

    /// New task's words for it ("Sandbox · aws-work"), or None when there's nothing to pick.
    pub fn label(&self) -> Option<String> {
        if self.dests.is_empty() {
            return None;
        }
        self.going_to().map(|n| format!("Sandbox · {}", if n == GRID { "wisp Grid" } else { n }))
    }

    /// The destination a `/sandbox` launch names: the picked one, unless the prompt names its own first.
    pub fn destination_for(&self, prompt: &str) -> Option<String> {
        if prompt.trim_start().starts_with('@') {
            return None;
        }
        self.picked.as_deref().filter(|p| self.going_to() == Some(*p)).map(str::to_owned)
    }

    /// `/sandbox`'s rows: the grid when signed in, then each destination, the one a sandbox goes to marked.
    pub fn items(&self) -> Vec<Item> {
        let at = self.going_to();
        let mark = |name: &str, rest: String| if at == Some(name) { format!("● {rest}") } else { rest };
        let grid = self.grid.then(|| Item {
            label: "wisp Grid".into(),
            kind: mark(GRID, if self.default.as_deref() == Some(GRID) { "default".into() } else { "sandbox".into() }),
            pick: Pick::Destination(GRID.into()),
        });
        let each = self.dests.iter().map(|d| {
            let name = s(d, "name");
            let kind = match not_ready(d) {
                Some(why) => why.to_owned(),
                None if d["default"] == Value::Bool(true) => "default".into(),
                None => format!("{} of {}", d["active"], d["maxSandboxes"]),
            };
            Item { label: name.to_owned(), kind: mark(name, kind), pick: Pick::Destination(name.to_owned()) }
        });
        grid.into_iter().chain(each).collect()
    }

    /// `name` picked: None when it can take a sandbox, else why not (said, the pick unchanged).
    pub fn pick(&mut self, name: &str) -> Option<String> {
        if self.ok(name) {
            self.picked = Some(name.to_owned());
            return None;
        }
        let why =
            self.dests.iter().find(|d| s(d, "name") == name).and_then(not_ready).unwrap_or("not signed in to a grid that makes sandboxes");
        Some(if why == "not set up" { format!("{name} isn't set up: wisp sandbox dest setup {name}") } else { format!("{name}: {why}") })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;

    fn pick() -> SandboxPick {
        let mut p = SandboxPick::default();
        assert!(p.info_came(&json!({ "enabled": true, "destinations": ["mac", "aws", "cf"], "defaultDestination": "mac" })));
        p.list_came(&json!({ "default": "mac", "destinations": [
            { "name": "mac", "bootstrappedAt": 1, "active": 1, "maxSandboxes": 5, "default": true, "missing": false },
            { "name": "aws", "bootstrappedAt": 1, "active": 0, "maxSandboxes": 5, "default": false, "missing": false },
            { "name": "cf", "bootstrappedAt": null, "active": 0, "maxSandboxes": 5, "default": false, "missing": false },
        ]}));
        p
    }

    #[test]
    fn sandbox_pick_lists_the_grid_then_each_destination_and_never_goes_where_it_cant() {
        let mut p = pick();
        let rows: Vec<(String, String)> = p.items().into_iter().map(|i| (i.label, i.kind)).collect();
        assert_eq!(
            rows,
            [("wisp Grid", "sandbox"), ("mac", "● default"), ("aws", "0 of 5"), ("cf", "not set up")]
                .map(|(a, b)| (a.to_owned(), b.to_owned()))
        );
        assert_eq!(p.label().as_deref(), Some("Sandbox · mac"));
        assert_eq!(p.destination_for("fix it"), None, "nothing picked: the server's default");
        assert_eq!(p.pick("aws"), None);
        assert_eq!(p.label().as_deref(), Some("Sandbox · aws"));
        assert_eq!(p.destination_for("fix it").as_deref(), Some("aws"));
        assert_eq!(p.destination_for("@mac fix it"), None, "the prompt's own wins");
        assert!(p.pick("cf").unwrap().contains("wisp sandbox dest setup cf"));
        assert_eq!(p.picked.as_deref(), Some("aws"), "a refused pick changes nothing");
        assert_eq!(p.pick("grid"), None);
        assert_eq!(p.label().as_deref(), Some("Sandbox · wisp Grid"));
    }

    #[test]
    fn with_no_destinations_nothing_changes() {
        let mut p = SandboxPick::default();
        assert!(!p.info_came(&json!({ "enabled": true, "logins": [], "env": [], "sandboxes": [] })));
        assert_eq!(p.label(), None);
        assert_eq!(p.destination_for("fix it"), None);
    }
}
