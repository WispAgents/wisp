//! The feed reducer (ADR-0221 §1): named cases, the order property (any arrival order of a turn's steps gives the same
//! items) and the golden every frontend's port is checked against (`tests/goldens/feed/`). `UPDATE_GOLDENS=1` rewrites
//! the golden: changing it is a deliberate act in the PR.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::cast_possible_wrap, clippy::cast_possible_truncation)]

use std::path::PathBuf;

use serde_json::json;
use wisp_runtime_api::feed::{Item, ItemKind, ItemStatus, Via};
use wisp_runtime_api::model::Step;
use wisp_runtime_core::feed::{Reducer, TurnEnd};

mod feed_common;
use feed_common::{Rng, error, output, random_turn, shuffled, step, text, tool};

fn items(r: &Reducer) -> Vec<Item> {
    r.items().cloned().collect()
}

#[test]
fn a_call_runs_until_its_output_closes_it() {
    let mut r = Reducer::new();
    assert_eq!(r.apply(&tool(1, "run", "Ran npm test", Some("c1"))), vec![1]);
    assert_eq!(r.get(1).unwrap().status, ItemStatus::Running);
    assert_eq!(r.apply(&output(2, "c1", "48 passed")), vec![1], "the output changes its call's item, not a new one");
    let it = r.get(1).unwrap();
    assert_eq!((it.status, it.end), (ItemStatus::Done, Some(2000)));
    assert_eq!(it.out.as_ref().map(|o| (o.text.as_str(), o.seq)), Some(("48 passed", 2)));
    assert_eq!(r.len(), 1);
}

#[test]
fn an_error_naming_its_call_fails_that_call() {
    let r = Reducer::from_steps(&[tool(1, "run", "Ran cargo build", Some("c1")), error(2, Some("c1"), "exit 101")], None);
    let it = r.get(1).unwrap();
    assert_eq!(it.status, ItemStatus::Failed);
    assert_eq!(it.out.as_ref().unwrap().text, "exit 101");
    assert_eq!(r.len(), 1, "no separate error row");
}

#[test]
fn an_error_naming_no_call_is_its_own_failed_item() {
    let r = Reducer::from_steps(&[error(1, None, "API overloaded")], None);
    let it = r.get(1).unwrap();
    assert_eq!((it.kind, it.status), (ItemKind::Error, ItemStatus::Failed));
}

#[test]
fn a_call_reported_once_run_or_with_no_call_id_is_done_at_once() {
    let ran = step(1, 1000, json!({ "kind": "tool", "tool": "read", "label": "Read a.ts", "callId": "c1", "output": "…" }));
    let bare = tool(2, "search", "Searched for feed", None);
    let r = Reducer::from_steps(&[ran, bare], None);
    assert_eq!(r.get(1).unwrap().status, ItemStatus::Done);
    assert_eq!(r.get(2).unwrap().status, ItemStatus::Done);
}

#[test]
fn a_cut_turn_interrupts_what_is_open_and_a_finished_one_closes_it() {
    let steps = [tool(1, "run", "Ran dev server", Some("c1")), tool(2, "read", "Read a", Some("c2")), output(3, "c2", "x")];
    let cut = Reducer::from_steps(&steps, Some((TurnEnd::Cut, 9000)));
    assert_eq!(cut.get(1).map(|i| (i.status, i.end)), Some((ItemStatus::Interrupted, Some(9000))));
    assert_eq!(cut.get(2).unwrap().status, ItemStatus::Done, "what ended stays as it ended");
    let fin = Reducer::from_steps(&steps, Some((TurnEnd::Finished, 9000)));
    assert_eq!(fin.get(1).unwrap().status, ItemStatus::Done);
}

#[test]
fn a_call_that_comes_after_its_turn_ended_closes_at_once_and_a_late_real_end_replaces_interrupted() {
    let mut r = Reducer::new();
    r.finish(TurnEnd::Cut, 5000);
    r.apply(&tool(1, "run", "Ran x", Some("c1")));
    assert_eq!(r.get(1).unwrap().status, ItemStatus::Interrupted);
    r.apply(&output(2, "c1", "done after all"));
    assert_eq!(r.get(1).unwrap().status, ItemStatus::Done);
}

#[test]
fn status_never_goes_backwards() {
    use ItemStatus::{Done, Failed, Interrupted, Running, Streaming};
    let all = [Streaming, Running, Done, Failed, Interrupted];
    for a in all {
        for b in all {
            let m = a.merge(b);
            if !a.open() {
                assert!(!m.open(), "{a:?} + {b:?} reopened as {m:?}");
            }
            if a == Failed {
                assert_eq!(m, Failed);
            }
            if b == Interrupted && !a.open() {
                assert_eq!(m, a, "interrupted only from open");
            }
        }
    }
}

#[test]
fn harness_subagents_and_wisp_handoffs_are_subagent_items() {
    let task = tool(1, "agent", "Explore the feed", Some("task1"));
    let inner =
        step(2, 2000, json!({ "kind": "tool", "tool": "read", "label": "Read x", "callId": "r1", "parent": "task1", "output": "…" }));
    let report = output(3, "task1", "Found 3 places");
    let handoff = tool(4, "agent", "Delegated to feed-research", None);
    let r = Reducer::from_steps(&[task, inner, report, handoff], None);
    let sub = r.get(1).unwrap();
    assert_eq!((sub.kind, sub.via, sub.status), (ItemKind::Subagent, Some(Via::Harness), ItemStatus::Done));
    assert_eq!(r.get(2).unwrap().parent.as_deref(), Some("task1"));
    let h = r.get(4).unwrap();
    assert_eq!((h.kind, h.via, h.status), (ItemKind::Subagent, Some(Via::Wisp), ItemStatus::Done));
}

#[test]
fn a_repeated_seq_is_ignored() {
    let mut r = Reducer::new();
    r.apply(&text(1, "hello"));
    assert_eq!(r.apply(&text(1, "hello again")), Vec::<u64>::new());
    assert_eq!(r.get(1).unwrap().text.as_deref(), Some("hello"));
}

#[test]
fn an_output_before_its_call_waits_for_it() {
    let mut r = Reducer::new();
    assert_eq!(r.apply(&output(2, "c1", "early")), Vec::<u64>::new(), "nothing to draw yet");
    assert_eq!(r.apply(&tool(1, "run", "Ran x", Some("c1"))), vec![1]);
    assert_eq!(r.get(1).map(|i| i.status), Some(ItemStatus::Done));
}

// ---------- the order property ----------

#[test]
fn the_items_depend_only_on_the_steps_never_their_order() {
    let mut rng = Rng(0x00C0_FFEE);
    for case in 0..400 {
        let steps = random_turn(&mut rng);
        let end = match rng.below(3) {
            0 => None,
            1 => Some((TurnEnd::Finished, 1_000_000)),
            _ => Some((TurnEnd::Cut, 1_000_000)),
        };
        let want = items(&Reducer::from_steps(&steps, end));
        for _ in 0..6 {
            let mut order = shuffled(&steps, &mut rng);
            // and some repeats
            if rng.below(2) == 0 && !order.is_empty() {
                let k = rng.below(order.len() as u64) as usize;
                order.push(order[k].clone());
            }
            let got = items(&Reducer::from_steps(&order, end));
            assert_eq!(got, want, "case {case}: another order gave other items");
        }
        // incremental = batch, and every reported id exists
        let mut r = Reducer::new();
        for s in &steps {
            for id in r.apply(s) {
                assert!(r.get(id).is_some(), "case {case}: apply reported a missing id {id}");
            }
        }
        if let Some((how, at)) = end {
            r.finish(how, at);
            assert!(r.items().all(|i| !i.status.open()), "case {case}: an item stayed open after the turn ended");
        }
        assert_eq!(items(&r), want, "case {case}: step by step differs from all at once");
    }
}

// ---------- the golden ----------

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/goldens/feed")
}

#[test]
fn a_real_shaped_turn_projects_to_its_pinned_items() {
    let dir = golden_dir();
    let steps: Vec<Step> = serde_json::from_str(&std::fs::read_to_string(dir.join("turn.steps.json")).unwrap()).unwrap();
    let r = Reducer::from_steps(&steps, Some((TurnEnd::Cut, 60_000)));
    let actual = format!("{}\n", serde_json::to_string_pretty(&items(&r)).unwrap());
    let file = dir.join("turn.items.json");
    if std::env::var("UPDATE_GOLDENS").as_deref() == Ok("1") || !file.exists() {
        std::fs::write(&file, &actual).unwrap();
    }
    let want = std::fs::read_to_string(&file).unwrap();
    assert!(want == actual, "turn.items.json changed: run with UPDATE_GOLDENS=1 if that is meant\n--- want\n{want}\n--- got\n{actual}");
}
