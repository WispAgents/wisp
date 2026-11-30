//! The audit log read (ADR-0153): filters, a team's own lines, paging both ways, pruning.
#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use super::*;
use crate::accounts::Accounts;
use crate::clock::{Clock as _, ManualClock};
use crate::teams::Teams;

const NOW: i64 = 1_800_000_000_000;
const DAY: i64 = 86_400_000;

fn q() -> Query {
    Query { limit: 100, ..Query::default() }
}

fn actions(rows: &[Value]) -> Vec<String> {
    rows.iter().map(|r| r["action"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn lines_are_filtered_by_action_user_team_and_time_and_paged_both_ways() {
    let db = Arc::new(Db::memory().unwrap());
    let clock = ManualClock::new(NOW);
    let a = Accounts { db: db.clone(), clock: clock.clone(), telemetry: None };
    let t = Teams::new(db.clone(), clock.clone());
    let (ada, bo) = (a.dev_user("ada").unwrap(), a.dev_user("bo").unwrap());
    t.create(&ada, "acme", "").unwrap();
    clock.advance(DAY);
    t.add(&ada, "acme", "bo", "member").unwrap();
    t.create(&bo, "beta", "").unwrap();
    clock.advance(DAY);
    t.remove(&ada, "acme", "bo").unwrap();

    let all = read(&db, &q()).unwrap();
    assert_eq!(actions(&all)[0], "team.member.remove", "newest first");
    assert!(all.iter().all(|r| r["at"].as_str().unwrap().ends_with('Z')));
    let teams = read(&db, &Query { action: Some("team.".into()), ..q() }).unwrap();
    assert_eq!(actions(&teams), ["team.member.remove", "team.create", "team.member.set", "team.create"]);
    let bos = read(&db, &Query { user: Some("bo".into()), ..q() }).unwrap();
    assert_eq!(actions(&bos), ["team.create"]);
    assert_eq!(bos[0]["actor"], "bo");
    assert_eq!(bos[0]["meta"]["team"], "beta");
    // a team's own lines: acme's, never beta's (hub.create is the grid's, with no actor)
    let acme = read(&db, &Query { team: Some(("acme".into(), "t_none".into())), ..q() }).unwrap();
    assert_eq!(actions(&acme), ["team.member.remove", "team.member.set", "team.create", "hub.create"]);
    assert!(acme.iter().any(|r| r["actor"].is_null()));
    // since: the last 12 hours only
    let recent = read(&db, &Query { since: Some(when("12h", clock.now_ms()).unwrap()), ..q() }).unwrap();
    assert_eq!(actions(&recent), ["team.member.remove"]);
    // a follower: oldest first after its cursor, a page at a time, nothing missed or repeated
    let first = read(&db, &Query { after: Some(0), limit: 2, ..q() }).unwrap();
    let next = read(&db, &Query { after: first[1]["id"].as_i64(), limit: 100, ..q() }).unwrap();
    assert_eq!(first.len() + next.len(), all.len());
    assert!(first[0]["id"].as_i64() < first[1]["id"].as_i64());
    // a page back from the newest
    let older = read(&db, &Query { before: all[0]["id"].as_i64(), ..q() }).unwrap();
    assert_eq!(older.len(), all.len() - 1);
    assert_eq!(jsonl(&all[..2]).lines().count(), 2);
    // kept a day: the first day's lines go, the last day's stay
    assert_eq!(prune(&db, 1, clock.now_ms()).unwrap(), 2);
    assert_eq!(actions(&read(&db, &q()).unwrap()), ["team.member.remove", "team.create", "hub.create", "team.member.set"]);
}

#[test]
fn a_query_reads_its_words_and_refuses_nonsense() {
    let get = |k: &str| match k {
        "since" => Some("7d".to_owned()),
        "limit" => Some("5000".to_owned()),
        "action" => Some("team.".to_owned()),
        _ => None,
    };
    let q = Query::of(get, NOW).unwrap();
    assert_eq!((q.since, q.limit, q.action.as_deref()), (Some(NOW - 7 * DAY), MAX_LIMIT, Some("team.")));
    assert_eq!(when("1700000000000", NOW).unwrap(), 1_700_000_000_000);
    assert!(when("soon", NOW).is_err());
    assert!(Query::of(|k| (k == "before").then(|| "x".to_owned()), NOW).is_err());
}
