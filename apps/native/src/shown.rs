//! What's shown to you by hand: how far a before and after is slid open, and which stop of a walk through code you're at.
//! On a call the walk goes along with what's said.

use std::collections::BTreeMap;

use serde_json::Value;
use wisp_view::model::s;

/// Past this many the first ones are forgotten: they open as they came.
const MOST: usize = 200;

/// What the lines that are lit are called on the page: it moves to keep them in sight.
pub const LIT: &str = "walk-lit";

#[derive(Debug, Default)]
pub struct Shown {
    swipes: BTreeMap<String, f32>,
    stops: BTreeMap<String, usize>,
}

/// The stops of a walk.
pub fn stops(b: &Value) -> impl Iterator<Item = &Value> {
    b.get("stops").and_then(Value::as_array).into_iter().flatten()
}

/// The two pictures of a before and after; None when it's told in words.
#[must_use]
pub fn sides(b: &Value) -> Option<[&Value; 2]> {
    let two = [b.get("before")?, b.get("after")?];
    two.iter().all(|x| !s(x, "path").is_empty()).then_some(two)
}

/// What a block is known by, wherever it's drawn: what's in it, as nothing else names it.
#[must_use]
pub fn key(task: &str, b: &Value) -> String {
    match sides(b) {
        Some([a, z]) => format!("{task}:{}:{}", s(a, "path"), s(z, "path")),
        None => stops(b).fold(format!("{task}:{}", s(b, "title")), |k, x| format!("{k}:{}:{}", s(x, "file"), x["lines"])),
    }
}

impl Shown {
    /// How much of the picture is as it was, 0 to 1.
    #[must_use]
    pub fn swipe(&self, key: &str) -> f32 {
        self.swipes.get(key).copied().unwrap_or(0.5)
    }

    pub fn swipe_to(&mut self, key: &str, at: f32) {
        if self.swipes.len() > MOST {
            self.swipes.clear();
        }
        self.swipes.insert(key.to_owned(), if at.is_finite() { at.clamp(0.0, 1.0) } else { 0.5 });
    }

    #[must_use]
    pub fn stop(&self, key: &str) -> usize {
        self.stops.get(key).copied().unwrap_or(0)
    }

    pub fn stop_at(&mut self, key: &str, i: usize) {
        if self.stops.len() > MOST {
            self.stops.clear();
        }
        self.stops.insert(key.to_owned(), i);
    }

    /// These words are heard now: the stop they belong to is the one that's lit. True when there is one.
    pub fn heard(&mut self, task: &str, screen: &[Value], words: &str) -> bool {
        let mut lit = false;
        for b in screen.iter().filter(|b| s(b, "type") == "walk") {
            if let Some(i) = stops(b).position(|x| !words.is_empty() && s(x, "say").trim() == words.trim()) {
                self.stop_at(&key(task, b), i);
                lit = true;
            }
        }
        lit
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_walk_follows_what_is_said_and_a_swipe_stays_in_its_picture() {
        let b = json!({ "type": "walk", "title": "Booking", "stops": [
            { "say": "First it asks who you are.", "file": "a.ts", "lines": [1, 2] }, { "say": "Then it looks for room.", "file": "a.ts", "lines": [5, 8] },
        ] });
        let (mut x, k) = (Shown::default(), key("t", &b));
        assert_eq!(x.stop(&k), 0);
        assert!(x.heard("t", std::slice::from_ref(&b), "Then it looks for room."));
        assert_eq!(x.stop(&k), 1);
        assert!(!x.heard("t", std::slice::from_ref(&b), "Anything else?"));
        assert_eq!(x.stop(&k), 1, "other words leave it where it is");
        x.swipe_to("p", 4.0);
        assert!((x.swipe("p") - 1.0).abs() < f32::EPSILON && (x.swipe("other") - 0.5).abs() < f32::EPSILON);
        x.swipe_to("p", f32::NAN);
        assert!((x.swipe("p") - 0.5).abs() < f32::EPSILON);
        assert!(sides(&json!({ "before": { "path": "a.png" }, "after": { "items": ["b"] } })).is_none());
    }
}
