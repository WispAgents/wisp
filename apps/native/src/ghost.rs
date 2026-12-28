//! What an answer suggests you say next, offered in the box: faded until Tab takes it.

use serde_json::Value;
use wisp_view::model::s;

use crate::state::App;

/// The follow-ups an answer suggests, in its order, one line each.
#[must_use]
pub fn suggested(blocks: &[Value]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let items = blocks.iter().filter(|b| s(b, "type") == "next").filter_map(|b| b.get("items")?.as_array()).flatten();
    for it in items {
        let one = it.as_str().unwrap_or_else(|| if s(it, "reply").is_empty() { s(it, "label") } else { s(it, "reply") }).trim();
        if !one.is_empty() && !one.contains('\n') && !out.iter().any(|x| x == one) {
            out.push(one.to_owned());
        }
    }
    out
}

/// The first that starts with what's typed, in any case.
#[must_use]
pub fn completes<'a>(typed: &str, all: &'a [String]) -> Option<&'a str> {
    let low = typed.to_lowercase();
    let fits = |x: &&String| x.chars().count() > typed.chars().count() && x.to_lowercase().starts_with(&low);
    if typed.contains('\n') { None } else { all.iter().find(fits).map(String::as_str) }
}

impl App {
    /// What Tab would write in the open task's box.
    #[must_use]
    pub fn offered_words(&self) -> Option<String> {
        if self.starts() || self.suggest.is_some() || self.just_said(self.draft_key()).is_some() {
            return None;
        }
        let last = self.turns.last().filter(|t| t.status == "done")?;
        let typed = self.drafts.get(self.draft_key()).map_or("", |d| d.text.as_str());
        completes(typed, &suggested(&last.blocks)).map(str::to_owned)
    }
}

#[cfg(test)]
mod tests {
    use super::{completes, suggested};
    use serde_json::json;

    #[test]
    fn the_first_that_fits_what_is_typed_is_offered() {
        let b = [json!({ "type": "next", "items": ["Ship it", { "label": "Tests", "reply": "Run the tests" }, "two\nlines", "Ship it"] })];
        let all = suggested(&b);
        assert_eq!(all, ["Ship it", "Run the tests"]);
        assert_eq!(completes("", &all), Some("Ship it"));
        assert_eq!(completes("run", &all), Some("Run the tests"));
        assert_eq!((completes("Ship it", &all), completes("no", &all), completes("a\n", &all)), (None, None, None));
    }
}
