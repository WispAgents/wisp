//! A plan about to go unused: a week that resets within a day with a fifth or more of it left. Home says so, with a way
//! to start a task on it.

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::state::{App, now_ms};

const HOUR: i64 = 3_600_000;
const SOON: i64 = 24 * HOUR;
/// How often Home asks again.
const OLD: i64 = 5 * 60_000;

#[derive(Debug, Clone, PartialEq)]
pub struct Spare {
    pub agent: String,
    /// "" for its own sign-in
    pub account: String,
    pub label: String,
    /// 0 to 1
    pub left: f64,
    pub resets: i64,
    /// what a dismissal is kept under
    pub key: String,
}

/// The spare windows of one agent's accounts: none on an account that's used up somewhere, or that runs out by itself.
fn of(agent: &str, plans: &Value, now: i64) -> Vec<Spare> {
    let mut out = Vec::new();
    for a in plans.as_array().into_iter().flatten() {
        let n = |w: &Value, k: &str| w.get(k).and_then(Value::as_i64).unwrap_or(0);
        let used = |w: &Value| w.get("used").and_then(Value::as_f64).unwrap_or(0.0);
        let live: Vec<&Value> =
            a.get("windows").and_then(Value::as_array).into_iter().flatten().filter(|w| n(w, "resetsAt") > now).collect();
        if live.iter().any(|w| used(w) >= 0.995) {
            continue;
        }
        let account = Some(s(a, "account")).filter(|x| *x != "default").unwrap_or_default().to_owned();
        for w in live {
            let resets = n(w, "resetsAt");
            if n(w, "ms") < SOON || resets - now > SOON || used(w) > 0.8 || n(w, "hitAt") > 0 {
                continue;
            }
            let key = format!("{agent}:{account}:{}", s(w, "id"));
            out.push(Spare {
                agent: agent.to_owned(),
                account: account.clone(),
                label: s(w, "label").to_lowercase(),
                left: 1.0 - used(w),
                resets,
                key,
            });
        }
    }
    out
}

impl App {
    /// Reads the plans for Home, when what's there is old.
    pub fn look_spare(&mut self) {
        let now = now_ms();
        if self.spared.0 + OLD > now || self.agents.is_empty() || self.conf.get("budget.spareCard").is_some_and(|v| off(v)) {
            return;
        }
        self.spared.0 = now;
        for id in self.agents.iter().map(|a| a.id.clone()).filter(|a| a != "auto" && a != "wisp").collect::<Vec<_>>() {
            self.read(&format!("spare-{id}"), "budget.view", json!({ "agent": id, "named": true }));
        }
    }

    /// The two that reset first, without the ones you put away and the agent you've picked already.
    #[must_use]
    pub fn spare(&self) -> Vec<Spare> {
        if self.conf.get("budget.spareCard").is_some_and(|v| off(v)) {
            return Vec::new();
        }
        let now = now_ms();
        let gone = |x: &Spare| self.spared.1.iter().any(|(k, at)| *k == x.key && (at - x.resets).abs() < 10 * 60_000);
        let mut v: Vec<Spare> = self
            .agents
            .iter()
            .filter(|a| a.id != self.pick.agent)
            .flat_map(|a| of(&a.id, self.got(&format!("spare-{}", a.id)), now))
            .filter(|x| !gone(x))
            .collect();
        v.sort_by_key(|x| x.resets);
        v.truncate(2);
        v
    }

    pub fn hide_spare(&mut self, x: &Spare) {
        let now = now_ms();
        self.spared.1.retain(|(k, at)| *k != x.key && *at > now - HOUR);
        self.spared.1.push((x.key.clone(), x.resets));
        self.keep();
    }

    /// The next task runs on it.
    pub fn use_spare(&mut self, x: &Spare) {
        self.run_once(&x.agent, "", "");
        self.pick.account.clone_from(&x.account);
        self.focus = Some("prompt");
    }
}

fn off(row: &Value) -> bool {
    let v = row.get("value").unwrap_or(row);
    v == &Value::Bool(false) || v.as_str() == Some("off")
}

#[cfg(test)]
mod tests {
    use super::of;
    use serde_json::json;

    #[test]
    fn only_a_long_window_with_room_that_resets_soon_is_spare() {
        let h = 3_600_000_i64;
        let w = |used: f64, ms: i64, resets: i64| json!({ "id": "w", "label": "Weekly", "used": used, "ms": ms, "resetsAt": resets });
        let one = |w: serde_json::Value| of("codex", &json!([{ "account": "default", "windows": [w] }]), 0).len();
        assert_eq!(one(w(0.6, 168 * h, 5 * h)), 1);
        assert_eq!(one(w(0.9, 168 * h, 5 * h)), 0, "little left");
        assert_eq!(one(w(0.6, 5 * h, 5 * h)), 0, "a short window always resets soon");
        assert_eq!(one(w(0.6, 168 * h, 50 * h)), 0, "not soon");
        let both = json!([{ "account": "work", "windows": [w(0.1, 168 * h, 5 * h), w(1.0, 5 * h, h)] }]);
        assert!(of("codex", &both, 0).is_empty(), "a task there would only wait");
        let x = &of("codex", &json!([{ "account": "work", "windows": [w(0.62, 168 * h, 5 * h)] }]), 0)[0];
        assert_eq!((x.account.as_str(), x.key.as_str(), x.label.as_str()), ("work", "codex:work:w", "weekly"));
    }
}
