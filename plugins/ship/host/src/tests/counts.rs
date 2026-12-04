//! The task head's Changes +n −n on the row (`changed`): counted with each recheck, again when the worktree is written
//! (an edit in a running turn, a Revert heard through git.service), never what's left to ship mid-turn; a gone folder
//! has none, a git failure keeps what was shown.

use wisp_ship_api::Changed;

use super::h;
use crate::count::touches_files;

#[tokio::test]
async fn a_recheck_counts_the_worktrees_changes_onto_the_row() {
    let h = h();
    let wts = h.track("t", &[("repo", None)]);
    h.git.lock().stats.insert(wts[0].path.clone(), vec![(3, 1), (2, 0)]);
    h.ship.recheck(&h.call, "t", false).await.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(h.task("t").changed, Some(Changed { files: 2, plus: 5, minus: 1 }));
    assert_eq!(h.git.logged("numstat"), [format!("numstat {} origin/main", wts[0].path)], "against the worktree's base, from --numstat");
    let mut row = std::collections::BTreeMap::new();
    wisp_ship_core::slot::row_fields(&wisp_ship_core::slot::ext_of(&h.task("t")), &mut row);
    assert_eq!(row.get("changed"), Some(&serde_json::json!({ "files": 2, "plus": 5, "minus": 1 })));
    // nothing changed: no figures on the row
    h.git.lock().stats.insert(wts[0].path.clone(), vec![]);
    h.ship.recheck(&h.call, "t", false).await.unwrap_or_else(|e| panic!("{e}"));
    let mut row = std::collections::BTreeMap::new();
    wisp_ship_core::slot::row_fields(&wisp_ship_core::slot::ext_of(&h.task("t")), &mut row);
    assert_eq!(row.get("changed"), None);
}

#[tokio::test]
async fn a_recount_mid_turn_moves_the_figures_but_not_whats_left_to_ship() {
    let h = h();
    let wts = h.track("t", &[("repo", None)]);
    h.dirty(&wts[0], 1);
    h.git.lock().stats.insert(wts[0].path.clone(), vec![(1, 0)]);
    h.ship.recheck(&h.call, "t", false).await.unwrap_or_else(|e| panic!("{e}"));
    h.ship.tasks.set_live("t", true);
    h.dirty(&wts[0], 4);
    h.git.lock().stats.insert(wts[0].path.clone(), vec![(1, 0), (7, 2), (0, 3), (1, 1)]);
    h.ship.recount(&h.call, "t").await;
    let t = h.task("t");
    assert_eq!(t.changed, Some(Changed { files: 4, plus: 9, minus: 6 }));
    assert_eq!(t.to_ship.map(|s| s.dirty), Some(1), "Ship it's state waits for the turn's end");
}

#[tokio::test]
async fn a_write_heard_through_git_asks_for_a_recount_of_its_tasks_only() {
    let h = h();
    let wts = h.track("t", &[("repo", None)]);
    let other = h.track("u", &[("other", None)]);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    h.ship.on_recount(tx);
    h.ship.recheck(&h.call, "t", false).await.unwrap_or_else(|e| panic!("{e}"));
    h.ship.recheck(&h.call, "u", false).await.unwrap_or_else(|e| panic!("{e}"));
    // a Revert in t's Changes pane
    h.git.wrote(&wts[0].path);
    assert_eq!(rx.try_recv().ok().as_deref(), Some("t"));
    assert!(rx.try_recv().is_err(), "u's folder wasn't written");
    h.git.wrote(&other[0].path);
    assert_eq!(rx.try_recv().ok().as_deref(), Some("u"));
    // a task that went: its folder names it no more
    h.ship.unwatch("t");
    h.git.wrote(&wts[0].path);
    assert!(rx.try_recv().is_err());
}

#[tokio::test]
async fn a_gone_folder_has_no_figures_and_a_git_failure_keeps_them() {
    let h = h();
    let wts = h.track("t", &[("repo", None)]);
    h.git.lock().stats.insert(wts[0].path.clone(), vec![(2, 2)]);
    h.ship.recount(&h.call, "t").await;
    assert_eq!(h.task("t").changed.map(|c| c.files), Some(1));
    h.git.lock().stats_fail = Some("index.lock".into());
    h.ship.recount(&h.call, "t").await;
    assert_eq!(h.task("t").changed.map(|c| c.files), Some(1), "git couldn't say: what was shown stays");
    std::fs::remove_dir_all(&wts[0].path).unwrap_or_else(|e| panic!("{e}"));
    h.ship.recount(&h.call, "t").await;
    assert_eq!(h.task("t").changed, None, "the worktree is gone (merged and removed): no figures");
}

#[test]
fn edits_and_commands_touch_files_reads_and_text_dont() {
    use wisp_runtime_api::model::Step;
    let tool = |kind: &str| -> Step {
        serde_json::from_value(serde_json::json!({ "seq": 1, "t": 0, "kind": "tool", "tool": kind, "label": "x" }))
            .unwrap_or_else(|e| panic!("{e}"))
    };
    assert!(touches_files(&[tool("read"), tool("edit")]));
    assert!(touches_files(&[tool("run")]));
    assert!(!touches_files(&[tool("read"), tool("search")]));
    assert!(!touches_files(&[]));
}
