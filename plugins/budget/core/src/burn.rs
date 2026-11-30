//! Burn-rate watch (TRY-37, ADR-0150): how much of each plan window a harness version takes per 1M tokens, so an
//! update that quietly makes the plan cost more per token stands out (agy 1.5.17 took 4x 1.5.16's). Each run that
//! ends adds its tokens and what the windows moved during it (`Acc::run`, the same share Drain watch counts) to its
//! (window, model, version) cell. A version is compared with the one seen before it, one model at a time, once both
//! have `MIN_TOKENS`: a model switch or a few runs never read as a jump.

use serde::{Deserialize, Serialize};
use wisp_budget_api::{BurnJump, BurnRate};

use crate::state::Acc;
use crate::windows::{H, window_label};

/// Tokens each side needs before a version is compared (the ticket's 2M).
pub const MIN_TOKENS: f64 = 2_000_000.0;
/// The smallest jump the watch can be set to warn at.
pub const MIN_JUMP: f64 = 1.5;
/// Cells kept per account: the newest by last use.
const KEEP: usize = 48;
/// A cell not used for this long goes.
const AGE: i64 = 60 * 24 * H;
/// Dismissed jumps kept.
const SEEN_KEEP: usize = 16;

/// What one harness version took on one window with one model.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BurnCell {
    pub window: String,
    pub model: String,
    pub version: String,
    pub tokens: f64,
    /// what the window moved (0..1) during these runs
    pub du: f64,
    pub runs: u32,
    pub first: i64,
    pub last: i64,
}

impl BurnCell {
    /// Percent of the window per 1M tokens.
    pub fn per_m(&self) -> f64 {
        if self.tokens > 0.0 { self.du * 100.0 / (self.tokens / 1e6) } else { 0.0 }
    }
}

/// A run ended (before `drain::spend` clears `acc.run`): its tokens and each window's move go to its version's
/// cells. No version, no model or no tokens: nothing to compare, nothing kept.
#[allow(clippy::cast_precision_loss, reason = "a token count well under 2^52")]
pub fn note(acc: &mut Acc, model: &str, version: Option<&str>, tokens: Option<u64>, now: i64) -> bool {
    let (Some(version), Some(tokens)) = (version.map(str::trim).filter(|v| !v.is_empty()), tokens.filter(|t| *t > 0)) else {
        return false;
    };
    if model.is_empty() || acc.windows.is_empty() {
        return false;
    }
    let ids: Vec<String> = acc.windows.keys().cloned().collect();
    for id in ids {
        let du = acc.run.get(&id).copied().unwrap_or(0.0).max(0.0);
        let i = if let Some(i) = acc.burn.iter().position(|c| c.window == id && c.model == model && c.version == version) {
            i
        } else {
            acc.burn.push(BurnCell {
                window: id.clone(),
                model: model.to_owned(),
                version: version.to_owned(),
                first: now,
                ..BurnCell::default()
            });
            acc.burn.len() - 1
        };
        let c = &mut acc.burn[i];
        c.tokens += tokens as f64;
        c.du += du;
        c.runs += 1;
        c.last = now;
    }
    acc.burn.retain(|c| c.last > now - AGE);
    if acc.burn.len() > KEEP {
        acc.burn.sort_by_key(|c| std::cmp::Reverse(c.last));
        acc.burn.truncate(KEEP);
    }
    true
}

/// Every version's rate, by window then model, the newest version first.
pub fn rates(acc: &Acc) -> Vec<BurnRate> {
    let mut cells: Vec<&BurnCell> = acc.burn.iter().filter(|c| c.tokens > 0.0).collect();
    cells.sort_by(|a, b| (&a.window, &a.model, std::cmp::Reverse(a.first)).cmp(&(&b.window, &b.model, std::cmp::Reverse(b.first))));
    cells
        .into_iter()
        .map(|c| BurnRate {
            window: c.window.clone(),
            label: window_label(&c.window, acc.windows.get(&c.window).and_then(|w| w.ms)),
            model: c.model.clone(),
            version: c.version.clone(),
            per_m: c.per_m(),
            tokens: c.tokens,
            runs: c.runs,
            enough: c.tokens >= MIN_TOKENS,
            since: c.first,
        })
        .collect()
}

/// The biggest jump at `at_least` or more: on a window and model, the newest version against the one seen just
/// before it, both with `MIN_TOKENS` and a rate. A dismissed one (`acc.burn_seen`) stays quiet.
pub fn jump(acc: &Acc, at_least: f64) -> Option<BurnJump> {
    let mut best: Option<BurnJump> = None;
    let mut pairs: Vec<(&str, &str)> = acc.burn.iter().map(|c| (c.window.as_str(), c.model.as_str())).collect();
    pairs.sort_unstable();
    pairs.dedup();
    for (window, model) in pairs {
        let mut vs: Vec<&BurnCell> = acc.burn.iter().filter(|c| c.window == window && c.model == model).collect();
        vs.sort_by_key(|c| std::cmp::Reverse(c.first));
        let (Some(to), Some(from)) = (vs.first(), vs.get(1)) else { continue };
        if to.tokens < MIN_TOKENS || from.tokens < MIN_TOKENS || from.per_m() <= 0.0 {
            continue;
        }
        let ratio = to.per_m() / from.per_m();
        let id = format!("burn:{window}|{model}|{}|{}", from.version, to.version);
        if ratio < at_least.max(MIN_JUMP) || acc.burn_seen.contains(&id) || best.as_ref().is_some_and(|b| b.ratio >= ratio) {
            continue;
        }
        best = Some(BurnJump {
            id,
            window: window.to_owned(),
            label: window_label(window, acc.windows.get(window).and_then(|w| w.ms)),
            model: model.to_owned(),
            from: from.version.clone(),
            to: to.version.clone(),
            ratio,
            from_per_m: from.per_m(),
            to_per_m: to.per_m(),
        });
    }
    best
}

/// Dismiss on the jump's card: quiet until another pair of versions jumps.
pub fn dismiss(acc: &mut Acc, id: &str) -> bool {
    if !id.starts_with("burn:") || acc.burn_seen.iter().any(|x| x == id) {
        return false;
    }
    acc.burn_seen.push(id.to_owned());
    if acc.burn_seen.len() > SEEN_KEEP {
        let extra = acc.burn_seen.len() - SEEN_KEEP;
        acc.burn_seen.drain(..extra);
    }
    true
}

/// The card's words: "agy 1.5.17 uses 4.0x the plan per token of 1.5.16" and the numbers behind it.
pub fn jump_words(j: &BurnJump, harness: &str) -> (String, String) {
    (
        format!("{harness} {} uses {:.1}x the plan per token of {}", j.to, j.ratio, j.from),
        format!(
            "On {} with {}, {} takes {:.2}% of the {} window per 1M tokens; {} took {:.2}%.",
            harness, j.model, j.to, j.to_per_m, j.label, j.from, j.from_per_m
        ),
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use wisp_budget_api::{LimitWindow, LimitsReport};

    use super::*;
    use crate::Budget;

    fn at(used: f64) -> LimitsReport {
        LimitsReport {
            windows: vec![LimitWindow { id: "five_hour".into(), used, resets_at: Some(30 * 24 * H), ms: Some(5 * H), slot: None }],
            ..LimitsReport::default()
        }
    }

    /// `n` runs of 500k tokens on `model` and `version`, each moving the window by `step`.
    fn runs(b: &mut Budget, used: &mut f64, t: &mut i64, model: &str, version: Option<&str>, n: u32, step: f64) {
        for _ in 0..n {
            b.record("antigravity", "default", &at(*used), *t - 60_000);
            *used += step;
            b.record("antigravity", "default", &at(*used), *t);
            b.burn_note("antigravity", "default", model, version, Some(500_000), *t);
            let _ = b.spend("antigravity", "default", 0.5, false, *t);
            *t += H;
        }
    }

    fn acc(b: &Budget) -> &Acc {
        b.get("antigravity", "default").unwrap()
    }

    /// The ticket's case: agy 1.5.17 took 4x 1.5.16's plan per token. Each version's rate shows, newest first, and the
    /// card names the two versions and the ratio.
    #[test]
    fn an_update_that_takes_4x_the_plan_per_token_is_a_jump() {
        let (mut b, mut used, mut t) = (Budget::load(Vec::new()), 0.0, H);
        runs(&mut b, &mut used, &mut t, "gemini-3-pro", Some("1.5.16"), 5, 0.01);
        runs(&mut b, &mut used, &mut t, "gemini-3-pro", Some("1.5.17"), 5, 0.04);
        let rows = rates(acc(&b));
        assert_eq!(rows.iter().map(|x| x.version.as_str()).collect::<Vec<_>>(), ["1.5.17", "1.5.16"]);
        assert!((rows[1].per_m - 2.0).abs() < 1e-9, "1% per 500k tokens is 2% per 1M: {}", rows[1].per_m);
        assert!(rows.iter().all(|x| x.enough && x.runs == 5 && (x.tokens - 2_500_000.0).abs() < 1.0));
        let jmp = jump(acc(&b), MIN_JUMP).unwrap();
        assert_eq!((jmp.from.as_str(), jmp.to.as_str(), jmp.window.as_str()), ("1.5.16", "1.5.17", "five_hour"));
        assert!((jmp.ratio - 4.0).abs() < 1e-9, "{}", jmp.ratio);
        assert!(jump(acc(&b), 5.0).is_none(), "set to warn at 5x: quiet");
        assert_eq!(jump_words(&jmp, "Antigravity").0, "Antigravity 1.5.17 uses 4.0x the plan per token of 1.5.16");
        // the account's view carries both, through budget.view
        let view = b.view("antigravity", t);
        assert_eq!(view[0].burn.len(), 2);
        assert_eq!(view[0].burn_jump.as_ref().map(|x| x.id.as_str()), Some("burn:five_hour|gemini-3-pro|1.5.16|1.5.17"));
    }

    /// Too few tokens on either side, a model switch, a cheaper update or no version: nothing to warn about.
    #[test]
    fn few_tokens_a_model_switch_a_cheaper_update_or_no_version_is_no_jump() {
        let (mut b, mut used, mut t) = (Budget::load(Vec::new()), 0.0, H);
        runs(&mut b, &mut used, &mut t, "m1", Some("1.0"), 5, 0.01);
        runs(&mut b, &mut used, &mut t, "m1", Some("1.1"), 3, 0.04);
        assert!(jump(acc(&b), MIN_JUMP).is_none(), "1.5M tokens on 1.1: not enough yet");
        assert!(rates(acc(&b)).iter().any(|r| r.version == "1.1" && !r.enough));
        // the same version on another model starts its own line: the new model's cost is no jump
        runs(&mut b, &mut used, &mut t, "m2", Some("1.1"), 5, 0.08);
        assert!(jump(acc(&b), MIN_JUMP).is_none(), "m2 has one version only");
        // cheaper after the update
        runs(&mut b, &mut used, &mut t, "m2", Some("1.2"), 5, 0.02);
        assert!(jump(acc(&b), MIN_JUMP).is_none());
        // no version, no tokens: not kept
        let before = acc(&b).burn.clone();
        assert!(!b.burn_note("antigravity", "default", "m2", None, Some(1), t));
        assert!(!b.burn_note("antigravity", "default", "m2", Some(" "), Some(1), t));
        assert!(!b.burn_note("antigravity", "default", "m2", Some("1.2"), None, t));
        assert_eq!(acc(&b).burn, before);
    }

    /// Dismiss quiets that pair; a later update that jumps again shows. Old cells go, and an account keeps 48 at most.
    #[test]
    fn dismiss_quiets_the_pair_and_the_cells_stay_bounded() {
        let (mut b, mut used, mut t) = (Budget::load(Vec::new()), 0.0, H);
        runs(&mut b, &mut used, &mut t, "m", Some("1"), 5, 0.01);
        runs(&mut b, &mut used, &mut t, "m", Some("2"), 5, 0.03);
        let j = jump(acc(&b), MIN_JUMP).unwrap();
        assert!(b.dismiss_drain("antigravity", "default", &j.id, t));
        assert!(!b.dismiss_drain("antigravity", "default", &j.id, t), "once");
        assert!(jump(acc(&b), MIN_JUMP).is_none());
        runs(&mut b, &mut used, &mut t, "m", Some("3"), 5, 0.09);
        assert_eq!(jump(acc(&b), MIN_JUMP).map(|j| (j.from, j.to)), Some(("2".into(), "3".into())));
        for v in 0..60 {
            runs(&mut b, &mut used, &mut t, "m", Some(&format!("9.{v}")), 1, 0.0);
        }
        assert!(acc(&b).burn.len() <= KEEP);
        t += AGE + H;
        runs(&mut b, &mut used, &mut t, "m", Some("10"), 1, 0.0);
        assert_eq!(acc(&b).burn.len(), 1, "unused for 60 days: gone");
    }
}
