//! Turns built step by step for the feed's tests (the reducer's and the projection's).
#![allow(dead_code, clippy::unwrap_used, clippy::cast_possible_wrap, clippy::cast_possible_truncation)]

use serde_json::{Value, json};
use wisp_runtime_api::model::Step;

pub fn step(seq: u64, t: i64, activity: Value) -> Step {
    let mut v = activity;
    v["seq"] = json!(seq);
    v["t"] = json!(t);
    serde_json::from_value(v).unwrap()
}

pub fn tool(seq: u64, tool: &str, label: &str, call: Option<&str>) -> Step {
    let mut v = json!({ "kind": "tool", "tool": tool, "label": label });
    if let Some(c) = call {
        v["callId"] = json!(c);
    }
    step(seq, seq as i64 * 1000, v)
}

pub fn output(seq: u64, call: &str, text: &str) -> Step {
    step(seq, seq as i64 * 1000, json!({ "kind": "tool_output", "callId": call, "text": text }))
}

pub fn error(seq: u64, call: Option<&str>, text: &str) -> Step {
    let mut v = json!({ "kind": "tool_error", "name": "Bash", "text": text });
    if let Some(c) = call {
        v["callId"] = json!(c);
    }
    step(seq, seq as i64 * 1000, v)
}

pub fn text(seq: u64, s: &str) -> Step {
    step(seq, seq as i64 * 1000, json!({ "kind": "text", "text": s }))
}

/// splitmix64: a seeded, dependency-free generator for the property below.
pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// A random but well-formed turn: calls (some with a parent subagent), their outputs and errors (each call id used by
/// one call), wisp hand-offs, prose, thoughts, notices and stray errors.
pub fn random_turn(rng: &mut Rng) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut seq = 0u64;
    let mut next = |steps: &mut Vec<Step>, v: Value| {
        seq += 1;
        steps.push(step(seq, seq as i64 * 100, v));
    };
    let n = 3 + rng.below(40);
    let mut subagent: Option<String> = None;
    for i in 0..n {
        let call = format!("c{i}");
        match rng.below(9) {
            0 => next(&mut steps, json!({ "kind": "text", "text": format!("prose {i}") })),
            1 => next(&mut steps, json!({ "kind": "thinking", "text": format!("thought {i}") })),
            2 => next(&mut steps, json!({ "kind": "notice", "text": "Retrying", "tone": "warn" })),
            3 => {
                next(&mut steps, json!({ "kind": "tool", "tool": "agent", "label": "Explore", "callId": call }));
                subagent = Some(call.clone());
            }
            4 => next(&mut steps, json!({ "kind": "tool_error", "name": "Bash", "text": "stray" })),
            // wisp's hand-off: no call, it may join an agent call still open (one delegation, one row)
            5 => next(&mut steps, json!({ "kind": "tool", "tool": "agent", "label": format!("Delegated to d{i}") })),
            _ => {
                let kind = ["read", "run", "edit", "search"][rng.below(4) as usize];
                let mut v = json!({ "kind": "tool", "tool": kind, "label": format!("{kind} {i}"), "callId": call });
                if let (Some(p), true) = (&subagent, rng.below(2) == 0) {
                    v["parent"] = json!(p);
                }
                if rng.below(5) == 0 {
                    v["output"] = json!("inline");
                }
                next(&mut steps, v);
            }
        }
        // close some of the calls opened so far: an output, an error, or both
        if rng.below(2) == 0 && i > 0 {
            let c = format!("c{}", rng.below(i + 1));
            match rng.below(3) {
                0 => next(&mut steps, json!({ "kind": "tool_output", "callId": c, "text": format!("out {i}") })),
                1 => next(&mut steps, json!({ "kind": "tool_error", "name": "Bash", "callId": c, "text": format!("err {i}") })),
                _ => {
                    next(&mut steps, json!({ "kind": "tool_output", "callId": c, "text": format!("out {i}") }));
                    next(&mut steps, json!({ "kind": "tool_error", "name": "Bash", "callId": c, "text": format!("err {i}") }));
                }
            }
        }
    }
    steps
}

pub fn shuffled<T: Clone>(v: &[T], rng: &mut Rng) -> Vec<T> {
    let mut out = v.to_vec();
    for i in (1..out.len()).rev() {
        let j = rng.below(i as u64 + 1) as usize;
        out.swap(i, j);
    }
    out
}
