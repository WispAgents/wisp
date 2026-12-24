//! A plugin's button in the prompt box (ADR-0237), read before it's kept: what its code reaches for in the box and the
//! permission reading needs. The app is what holds it to a press: nothing here is a guard.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;
use wisp_kernel::look_box::{BUTTONS, PLACE};
use wisp_kernel::{Manifest, perm};

use crate::check::{Report, entries};

/// What a plugin asks for to read what you've typed.
pub const READ: &str = "box:read";
/// What its `wisp.box` has.
pub const API: [&str; 2] = ["insert", "read"];
/// How long after a press it may still use the box, in seconds.
pub const SOON: u64 = 5;
/// The longest words it puts there at once.
pub const LONGEST: usize = 4_000;

static USES: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\bwisp\s*\.\s*box\s*\.\s*([A-Za-z_$][\w$]*)").ok());
static BOX: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\bwisp\s*\.\s*(?:box|call|open)\b").ok());

/// Whether its button may read the box.
pub fn reads(m: &Manifest) -> bool {
    m.permissions.iter().any(|g| perm::covers(g, READ)) && entries(&m.contributes).iter().any(|e| e.place == PLACE)
}

/// What `code` does with the box, from a piece that stands in `place`.
pub(crate) fn code(path: &str, code: &str, place: &str, m: &Manifest, r: &mut Report) {
    let mut seen: Vec<&str> = Vec::new();
    for name in USES.as_ref().into_iter().flat_map(|re| re.captures_iter(code)).filter_map(|c| c.get(1)).map(|m| m.as_str()) {
        if seen.contains(&name) {
            continue;
        }
        seen.push(name);
        let have = API.map(|a| format!("wisp.box.{a}")).join(" and ");
        if place != PLACE {
            r.problems.push(format!("{path} uses wisp.box.{name}, which only a button in the prompt box ({PLACE}) may"));
        } else if !API.contains(&name) {
            r.problems
                .push(format!("{path} uses wisp.box.{name}: there is only {have}. Nothing sends, or picks an agent or mode, but the user"));
        } else if name == "read" && !m.permissions.iter().any(|g| perm::covers(g, READ)) {
            r.problems.push(format!("{path} uses wisp.box.read, which needs \"{READ}\": add it to permissions"));
        }
    }
}

/// A button with no card draws nothing: its code has something else to do.
pub(crate) fn silent(path: &str, code: &str, r: &mut Report) {
    if !BOX.as_ref().is_some_and(|re| re.is_match(code)) {
        r.problems.push(format!("{path} does nothing: its button has no card, and it uses neither wisp.box, wisp.call nor wisp.open"));
    }
    if code.contains("wisp.render") {
        r.notes.push(format!("{path}: wisp.render draws nothing for a button with \"card\": false"));
    }
}

/// How many it has, and a permission that nothing uses.
pub(crate) fn all(m: &Manifest, files: &BTreeMap<String, String>, r: &mut Report) {
    let its = entries(&m.contributes);
    let n = its.iter().filter(|e| e.place == PLACE).count();
    if n > BUTTONS {
        r.problems.push(format!("contributes.ui: {n} buttons in the prompt box: {BUTTONS} at most"));
    }
    let uses = its.iter().filter(|e| e.place == PLACE).filter_map(|e| files.get(&e.path)).any(|t| t.contains("read"));
    if m.permissions.iter().any(|g| g == READ) && !uses {
        r.notes.push(format!("permission \"{READ}\" is never used: leave it out, or the card says it reads what the user types"));
    }
}

/// Whether the entry's button opens a card.
pub(crate) fn has_card(x: &Value) -> bool {
    x.get("card") != Some(&Value::Bool(false))
}
