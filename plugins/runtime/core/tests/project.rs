//! The feed's projection (ADR-0221 §3): the owner's rules as named cases, a property over random turns (every item is
//! drawn exactly once, wherever it goes), and the goldens every frontend's port is checked against
//! (`tests/goldens/feed/rows.cases.json` → `rows.<case>.json`). `UPDATE_GOLDENS=1` rewrites them: changing one is a
//! deliberate act in the PR.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::cast_possible_wrap)]

use std::collections::HashSet;
use std::path::PathBuf;

use serde::Deserialize;
use serde_json::json;
use wisp_runtime_api::feed::{Count, Density, ItemKind, ItemStatus, Prefs, Row, RowKind};
use wisp_runtime_api::model::{Step, ToolKind};
use wisp_runtime_core::feed::{Reducer, TurnEnd};
use wisp_runtime_core::project::project;

mod feed_common;
use feed_common::{Rng, error, output, random_turn, step, text, tool};

fn quiet() -> Prefs {
    Prefs::default()
}

fn detailed() -> Prefs {
    Prefs { density: Density::Detailed, ..Prefs::default() }
}

/// The rows of `steps`; `end`: how the turn ended (`None`: still running).
fn rows(steps: &[Step], end: Option<TurnEnd>, prefs: &Prefs) -> Vec<Row> {
    let r = Reducer::from_steps(steps, end.map(|e| (e, 99_000)));
    project(r.items(), end.is_none(), prefs)
}

fn kinds(rows: &[Row]) -> Vec<RowKind> {
    rows.iter().map(|r| r.kind).collect()
}

fn thinking(seq: u64, s: &str) -> Step {
    step(seq, seq as i64 * 1000, json!({ "kind": "thinking", "text": s }))
}

fn call(seq: u64, kind: &str, id: &str) -> Step {
    tool(seq, kind, &format!("{kind} {id}"), Some(id))
}

#[test]
fn reads_and_searches_in_a_row_are_one_group_keyed_by_the_first_with_counts() {
    let steps = [call(1, "read", "r1"), output(2, "r1", "a"), call(3, "search", "s1"), call(4, "read", "r2")];
    let got = rows(&steps, None, &quiet());
    let g = &got[0];
    // the newest call under way (4) is on the now line only, never in the group too (QA #1)
    assert_eq!((g.kind, g.id, g.items.clone()), (RowKind::Group, 1, vec![1, 3]));
    assert_eq!(g.counts, vec![Count { tool: ToolKind::Read, n: 1 }, Count { tool: ToolKind::Search, n: 1 }]);
    assert_eq!(g.status, ItemStatus::Running, "a call still runs");
    assert_eq!(g.end, None);
    assert_eq!((got[1].kind, got[1].items.clone()), (RowKind::Now, vec![4]));
    // Detailed: every call its own row (owner, QA B)
    assert_eq!(kinds(&rows(&steps, None, &detailed())), [RowKind::Tool, RowKind::Tool, RowKind::Tool]);
    // a lone call is a group of one: when the next call joins, its row keeps its key
    let one = rows(&steps[..2], None, &quiet());
    assert_eq!((one[0].kind, one[0].id), (RowKind::Group, 1));
}

#[test]
fn quiet_groups_commands_and_detailed_gives_each_its_own_row() {
    let steps = [call(1, "read", "r1"), call(2, "run", "c1"), output(3, "c1", "ok"), call(4, "read", "r2")];
    assert_eq!(kinds(&rows(&steps, None, &quiet())), [RowKind::Group, RowKind::Now]);
    assert_eq!(kinds(&rows(&steps, None, &detailed())), [RowKind::Tool, RowKind::Tool, RowKind::Tool]);
}

#[test]
fn failures_edits_asks_refusals_errors_and_notices_always_get_their_own_row() {
    let steps = [
        call(1, "run", "c1"),
        error(2, Some("c1"), "exit 1"),
        tool(3, "edit", "Edited a.ts", Some("e1")),
        tool(4, "ask", "Which one?", None),
        step(5, 5000, json!({ "kind": "blocked", "tool": "Bash", "detail": "rm -rf /" })),
        error(6, None, "overloaded"),
        step(7, 7000, json!({ "kind": "notice", "text": "Retrying" })),
    ];
    let want = [RowKind::Tool, RowKind::Tool, RowKind::Ask, RowKind::Blocked, RowKind::Error, RowKind::Notice];
    let got = rows(&steps, None, &detailed());
    assert_eq!(kinds(&got)[..6], want);
    assert_eq!(got[0].status, ItemStatus::Failed);
    // a running Quiet turn: the failure joins the group under way and counts there, one fold (QA #1)
    let got = rows(&steps, None, &quiet());
    // (the edit still runs: it's the call under way, on the now line)
    assert_eq!(kinds(&got), [RowKind::Group, RowKind::Ask, RowKind::Blocked, RowKind::Error, RowKind::Notice, RowKind::Now]);
    assert_eq!(got[0].failed, 1);
    // and when the turn is done and folded, the same rows stay out of the fold
    let done = rows(&steps, Some(TurnEnd::Finished), &quiet());
    assert_eq!(
        kinds(&done),
        // nothing ended well to fold: no Worked line (QA r2)
        [RowKind::Edits, RowKind::Tool, RowKind::Ask, RowKind::Blocked, RowKind::Error, RowKind::Notice]
    );
    assert_eq!(done[1].status, ItemStatus::Failed, "the failure on its own row says it, not a fold line");
}

#[test]
fn a_running_quiet_turn_ends_with_now_naming_the_open_call() {
    let steps = [text(1, "Looking."), call(2, "read", "r1"), output(3, "r1", "a"), call(4, "run", "c1"), text(5, "Running it.")];
    let got = rows(&steps, None, &quiet());
    let now = got.last().unwrap();
    assert_eq!((now.kind, now.id, now.items.clone(), now.t), (RowKind::Now, 0, vec![4], 1000));
    assert_eq!(now.counts, vec![Count { tool: ToolKind::Read, n: 1 }, Count { tool: ToolKind::Run, n: 1 }]);
    assert!(!kinds(&rows(&steps, None, &detailed())).contains(&RowKind::Now), "Detailed shows the call itself");
    assert!(!kinds(&rows(&steps, Some(TurnEnd::Finished), &quiet())).contains(&RowKind::Now));
}

#[test]
fn a_finished_quiet_turn_folds_its_work_and_keeps_the_prose_after_its_last_call() {
    let steps = [
        thinking(1, "plan"),
        text(2, "Looking."),
        call(3, "read", "r1"),
        output(4, "r1", "a"),
        tool(5, "edit", "Edited a.ts", Some("e1")),
        output(6, "e1", "ok"),
        tool(7, "edit", "Edited b.ts", Some("e2")),
        output(8, "e2", "ok"),
        text(9, "Done: both files fixed."),
        text(10, "Anything else?"),
    ];
    let got = rows(&steps, Some(TurnEnd::Finished), &quiet());
    assert_eq!(kinds(&got), [RowKind::Worked, RowKind::Edits, RowKind::Answer, RowKind::Answer]);
    let w = &got[0];
    // the thought isn't in the fold unless asked (QA #5); its count is only what it holds (QA #2)
    assert_eq!((w.id, w.items.clone(), w.status, w.t), (2, vec![2, 3], ItemStatus::Done, 1000));
    assert_eq!(w.end, Some(8000), "the work ended with its last call, not with the answer");
    assert_eq!(w.counts, vec![Count { tool: ToolKind::Read, n: 1 }]);
    assert_eq!((got[1].id, got[1].items.clone()), (5, vec![5, 7]));
    assert_eq!(got[2].items, vec![9]);
    let asked = rows(&steps, Some(TurnEnd::Finished), &Prefs { thinking: true, ..quiet() });
    assert_eq!(asked[0].items, vec![1, 2, 3]);
    // Detailed never folds
    let d = rows(&steps, Some(TurnEnd::Finished), &detailed());
    assert_eq!(kinds(&d), [RowKind::Prose, RowKind::Tool, RowKind::Tool, RowKind::Tool, RowKind::Prose, RowKind::Prose]);
}

#[test]
fn a_turn_that_called_nothing_has_nothing_to_fold() {
    let steps = [thinking(1, "hm"), text(2, "Hello.")];
    assert_eq!(kinds(&rows(&steps, Some(TurnEnd::Finished), &quiet())), [RowKind::Prose]);
}

#[test]
fn a_turn_the_reader_opened_something_in_never_folds_under_them() {
    let steps = [text(1, "Looking."), call(2, "read", "r1"), output(3, "r1", "a"), text(4, "Done.")];
    let opened = Prefs { opened: vec![2], ..quiet() };
    assert_eq!(kinds(&rows(&steps, Some(TurnEnd::Finished), &opened)), [RowKind::Prose, RowKind::Group, RowKind::Prose]);
    // an id from another turn changes nothing
    let elsewhere = Prefs { opened: vec![777], ..quiet() };
    assert_eq!(kinds(&rows(&steps, Some(TurnEnd::Finished), &elsewhere))[0], RowKind::Worked);
}

#[test]
fn a_stopped_turn_folds_as_interrupted_and_shows_the_call_it_cut() {
    let steps = [call(1, "read", "r1"), output(2, "r1", "a"), call(3, "run", "c1")];
    let got = rows(&steps, Some(TurnEnd::Cut), &quiet());
    assert_eq!(kinds(&got), [RowKind::Worked, RowKind::Tool]);
    assert_eq!(got[0].status, ItemStatus::Interrupted);
    assert_eq!((got[1].id, got[1].status), (3, ItemStatus::Interrupted));
}

#[test]
fn a_harness_subagents_items_are_drawn_inside_it_one_level_deep() {
    let mut inner = call(3, "read", "r9");
    if let wisp_runtime_api::model::Activity::Tool { parent, .. } = &mut inner.activity {
        *parent = Some("task1".into());
    }
    let mut deeper = call(4, "agent", "task2");
    if let wisp_runtime_api::model::Activity::Tool { parent, .. } = &mut deeper.activity {
        *parent = Some("task1".into());
    }
    let steps = [call(1, "read", "r1"), call(2, "agent", "task1"), inner, deeper, output(5, "task1", "report")];
    let got = rows(&steps, None, &quiet());
    assert_eq!(kinds(&got), [RowKind::Group, RowKind::Subagent, RowKind::Now]);
    let s = &got[1];
    assert_eq!((s.id, s.status), (2, ItemStatus::Done));
    // its own rows, folded as a finished turn's would be, and a subagent it started stays one row (deeper opens it)
    assert_eq!(kinds(&s.children), [RowKind::Worked, RowKind::Subagent]);
    assert_eq!(s.children[1].children, Vec::<Row>::new(), "deeper opens its task");
    assert!(!got[0].items.contains(&3), "the subagent's read isn't the lead's");
    // a wisp hand-off has no call: nothing goes inside it here (its tasks have their own feeds)
    let handoff = [tool(1, "agent", "Delegated to coder", None)];
    let h = rows(&handoff, None, &quiet());
    assert_eq!((h[0].kind, h[0].children.len()), (RowKind::Subagent, 0));
}

#[test]
fn wisps_hand_off_joins_the_delegate_call_that_asked_for_it_one_delegation_one_row() {
    // the harness's `delegate` call (an agent call), wisp's hand-off written while it runs, the call's report
    let steps = [
        call(1, "read", "r1"),
        call(2, "agent", "d1"),
        tool(3, "agent", "Delegated to fn-counter, test-counter", None),
        output(4, "d1", "reports"),
    ];
    for prefs in [quiet(), detailed()] {
        let got = rows(&steps, None, &prefs);
        let sub: Vec<&Row> = got.iter().filter(|r| r.kind == RowKind::Subagent).collect();
        assert_eq!(sub.len(), 1, "one row for one delegation ({prefs:?}): {got:#?}");
        assert_eq!((sub[0].id, sub[0].items.clone()), (2, vec![2, 3]), "keyed by the call, the hand-off on it");
    }
    let now = rows(&steps, None, &quiet()).pop().unwrap();
    assert_eq!(now.counts.iter().map(|c| c.n).sum::<u32>(), 2, "the read and the delegation, not the hand-off again");
    // finished and folded, the delegation stays on its own row
    let done = rows(&steps, Some(TurnEnd::Finished), &quiet());
    assert_eq!(kinds(&done), [RowKind::Worked, RowKind::Subagent]);
    // a hand-off after its call ended, or with no call, stays a row of its own
    let late = [call(1, "agent", "d1"), output(2, "d1", "r"), tool(3, "agent", "Delegated to x", None)];
    let got = rows(&late, None, &detailed());
    assert_eq!(got.iter().filter(|r| r.kind == RowKind::Subagent).count(), 2);
    // a harness subagent with steps of its own is no delegate call: the hand-off doesn't join it
    let mut inner = call(3, "read", "r9");
    if let wisp_runtime_api::model::Activity::Tool { parent, .. } = &mut inner.activity {
        *parent = Some("task1".into());
    }
    let own = [call(1, "agent", "task1"), tool(2, "agent", "Delegated to y", None), inner];
    let got = rows(&own, None, &detailed());
    assert_eq!(got.iter().filter(|r| r.kind == RowKind::Subagent).count(), 2);
}

#[test]
fn a_thought_is_one_line_while_running_and_hidden_after_unless_asked() {
    let steps = [thinking(1, "plan"), call(2, "read", "r1"), output(3, "r1", "a"), thinking(4, "more"), text(5, "Done.")];
    let running = rows(&steps, None, &detailed());
    assert_eq!(kinds(&running), [RowKind::Thinking, RowKind::Tool, RowKind::Thinking, RowKind::Prose]);
    assert_eq!((running[0].t, running[0].end), (1000, Some(2000)), "it lasted until the next item began");
    assert_eq!(kinds(&rows(&steps, Some(TurnEnd::Finished), &detailed())), [RowKind::Tool, RowKind::Prose]);
    // Quiet while running: thinking shows live, never as rows that split the fold (QA #1)
    let q = [call(1, "read", "r1"), output(2, "r1", "a"), thinking(3, "hm"), call(4, "read", "r2"), output(5, "r2", "b")];
    assert_eq!(kinds(&rows(&q, None, &quiet())), [RowKind::Group, RowKind::Now]);
    assert_eq!(rows(&q, None, &quiet())[0].items, vec![1, 4]);
    let asked = Prefs { thinking: true, ..detailed() };
    assert_eq!(kinds(&rows(&steps, Some(TurnEnd::Finished), &asked))[0], RowKind::Thinking);
}

#[test]
fn a_call_the_stop_killed_is_interrupted_not_failed() {
    let steps = [call(1, "run", "c1"), error(2, Some("c1"), "Exit code 137"), call(3, "run", "c2"), error(4, Some("c2"), "exit 1")];
    let r = Reducer::from_steps(&steps, Some((TurnEnd::Cut, 9000)));
    let st: Vec<ItemStatus> = r.items().map(|i| i.status).collect();
    assert_eq!(st, [ItemStatus::Interrupted, ItemStatus::Failed], "a kill is a cut; a real failure stays one");
    // a turn that finished keeps an exit 137 a failure: nothing stopped it
    let r = Reducer::from_steps(&steps, Some((TurnEnd::Finished, 9000)));
    assert_eq!(r.items().next().unwrap().status, ItemStatus::Failed);
    // the kill's error coming after the stop ended the turn is a cut too
    let mut r = Reducer::from_steps(&steps[..1], Some((TurnEnd::Cut, 9000)));
    r.apply(&steps[1]);
    assert_eq!(r.items().next().unwrap().status, ItemStatus::Interrupted);
}

#[test]
fn waiting_on_subagents_is_a_wait_line_not_a_hand_off() {
    let steps = [tool(1, "agent", "Waiting on subagents", Some("w1")), output(2, "w1", "{\"reports\":[]}"), text(3, "Both done.")];
    let r = Reducer::from_steps(&steps, Some((TurnEnd::Finished, 9000)));
    let w = r.items().next().unwrap();
    assert_eq!((w.kind, w.tool), (ItemKind::Tool, Some(ToolKind::Wait)));
    let got = project(r.items(), false, &quiet());
    assert_eq!(kinds(&got), [RowKind::Worked, RowKind::Answer], "it folds, and counts as nothing (R3-09)");
    assert_eq!(got[0].counts.len(), 0);
}

#[test]
fn a_finished_quiet_turn_folds_its_trailing_thoughts_and_keeps_long_prose_before_its_tools() {
    let long = "word ".repeat(120);
    let steps = [text(1, &long), call(2, "read", "r1"), output(3, "r1", "a"), thinking(4, "so"), text(5, "Done.")];
    let got = rows(&steps, Some(TurnEnd::Finished), &Prefs { thinking: true, ..quiet() });
    // the long prose written first stays above the Worked line, where it was (QA r2)
    assert_eq!(kinds(&got), [RowKind::Prose, RowKind::Worked, RowKind::Answer]);
    assert_eq!(got[1].items, vec![2, 4], "the trailing thought is in the fold, the long prose on its own row");
    assert_eq!(got[0].items, vec![1]);
}

// ---------- every item, exactly once ----------

/// The items a row draws, with its children's.
fn drawn(rows: &[Row], out: &mut Vec<u64>) {
    for r in rows {
        if r.kind != RowKind::Now {
            out.extend(&r.items);
        }
        drawn(&r.children, out);
    }
}

#[test]
fn every_item_is_drawn_exactly_once_in_every_density_and_state() {
    let mut rng = Rng(0x5EED_F00D);
    for _ in 0..400 {
        let steps = random_turn(&mut rng);
        for end in [None, Some(TurnEnd::Finished), Some(TurnEnd::Cut)] {
            let r = Reducer::from_steps(&steps, end.map(|e| (e, 99_000)));
            for prefs in [quiet(), detailed(), Prefs { thinking: true, ..quiet() }, Prefs { thinking: true, ..detailed() }] {
                let got = project(r.items(), end.is_none(), &prefs);
                let mut ids = Vec::new();
                drawn(&got, &mut ids);
                let unique: HashSet<u64> = ids.iter().copied().collect();
                assert_eq!(unique.len(), ids.len(), "an item drawn twice: {got:#?}");
                // the call under way is on the now line only (QA #1)
                let now: HashSet<u64> = got.iter().filter(|r| r.kind == RowKind::Now).flat_map(|r| r.items.clone()).collect();
                // a thought may be left out (unless asked, but in Detailed while it runs); nothing else is
                for it in r.items().filter(|i| i.kind != ItemKind::Thinking) {
                    assert!(
                        unique.contains(&it.id) || now.contains(&it.id),
                        "item {} ({:?}) drawn nowhere ({prefs:?}, {end:?})",
                        it.id,
                        it.kind
                    );
                }
                if (end.is_none() && prefs.density == Density::Detailed) || prefs.thinking {
                    assert!(
                        r.items().all(|i| unique.contains(&i.id) || now.contains(&i.id)),
                        "a thought hidden while running or asked for"
                    );
                }
                let keys: Vec<u64> = got.iter().map(|r| r.id).collect();
                assert_eq!(keys.iter().copied().collect::<HashSet<_>>().len(), keys.len(), "two rows share a key");
            }
        }
    }
}

// ---------- the goldens ----------

#[derive(Deserialize)]
struct Case {
    name: String,
    steps: Vec<String>,
    #[serde(default)]
    end: Option<End>,
    prefs: Prefs,
}

#[derive(Deserialize)]
struct End {
    how: String,
    at: i64,
}

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/goldens/feed")
}

#[test]
fn the_golden_turns_project_to_their_pinned_rows() {
    let dir = golden_dir();
    let cases: Vec<Case> = serde_json::from_str(&std::fs::read_to_string(dir.join("rows.cases.json")).unwrap()).unwrap();
    let mut changed = Vec::new();
    for c in cases {
        let steps: Vec<Step> = c
            .steps
            .iter()
            .flat_map(|f| serde_json::from_str::<Vec<Step>>(&std::fs::read_to_string(dir.join(f)).unwrap()).unwrap())
            .collect();
        let end = c.end.map(|e| (if e.how == "cut" { TurnEnd::Cut } else { TurnEnd::Finished }, e.at));
        let r = Reducer::from_steps(&steps, end);
        let got = format!("{}\n", serde_json::to_string_pretty(&project(r.items(), end.is_none(), &c.prefs)).unwrap());
        let file = dir.join(format!("rows.{}.json", c.name));
        if std::env::var("UPDATE_GOLDENS").as_deref() == Ok("1") || !file.exists() {
            std::fs::write(&file, &got).unwrap();
        }
        if std::fs::read_to_string(&file).unwrap() != got {
            changed.push(c.name);
        }
    }
    assert!(changed.is_empty(), "rows changed for {changed:?}: run with UPDATE_GOLDENS=1 if that is meant");
}

#[test]
fn quiet_running_thoughts_join_the_group_they_sit_in_and_two_edits_to_one_file_are_one_file() {
    // QA r2: "Ran 1 command / Thinking 1s / Read 1 file" split the group, with Show thinking on
    let steps = [
        call(1, "run", "c1"),
        output(2, "c1", "ok"),
        thinking(3, "Which file?"),
        call(4, "read", "r1"),
        output(5, "r1", "a"),
        call(6, "run", "c2"),
    ];
    let asked = Prefs { thinking: true, ..quiet() };
    let got = rows(&steps, None, &asked);
    assert_eq!(kinds(&got), [RowKind::Group, RowKind::Now], "one group, the thought inside it");
    assert_eq!(got[0].items, vec![1, 3, 4]);
    assert_eq!(
        got[0].counts,
        vec![Count { tool: ToolKind::Run, n: 1 }, Count { tool: ToolKind::Read, n: 1 }],
        "a thought counts as nothing"
    );
    assert_eq!(kinds(&rows(&steps, None, &quiet())), [RowKind::Group, RowKind::Now], "without Show thinking it isn't drawn");
    // finished: two edits to one file are one file
    let e1 = step(1, 1000, json!({ "kind": "tool", "tool": "edit", "label": "Edit a.py", "callId": "e1", "file": "a.py" }));
    let e2 = step(3, 3000, json!({ "kind": "tool", "tool": "edit", "label": "Edit a.py", "callId": "e2", "file": "a.py" }));
    let done = rows(&[e1, output(2, "e1", "ok"), e2, output(4, "e2", "ok"), text(5, "Done.")], Some(TurnEnd::Finished), &quiet());
    let edits = done.iter().find(|r| r.kind == RowKind::Edits).unwrap();
    assert_eq!((edits.items.len(), edits.counts.clone()), (2, vec![Count { tool: ToolKind::Edit, n: 1 }]));
    assert!(!done.iter().any(|r| r.kind == RowKind::Worked), "a turn that only edited has no Worked line");
    // QA r3: with Show thinking, thoughts beside edits alone were folded into "Worked 7s · 0 actions": no call, no fold
    let t1 = thinking(1, "plan");
    let e1 = step(2, 2000, json!({ "kind": "tool", "tool": "edit", "label": "Edit a.py", "callId": "e1", "file": "a.py" }));
    let asked = Prefs { thinking: true, ..quiet() };
    let done = rows(&[t1, e1, output(3, "e1", "ok"), thinking(4, "check"), text(5, "Done.")], Some(TurnEnd::Finished), &asked);
    assert_eq!(kinds(&done), [RowKind::Thinking, RowKind::Thinking, RowKind::Edits, RowKind::Answer], "each thought on its line");
}
