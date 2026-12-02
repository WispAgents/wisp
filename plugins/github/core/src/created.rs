//! `pr.created` (ADR-0160), sans-IO: a pull request anyone opened in the project's repo, read from `gh pr list`
//! against what the last poll saw. `pr.opened` stays ship's event, a PR a wisp task opened; this one is GitHub's.
//!
//! The cursor keeps each open PR's number and whether it is a draft (`{ "<number>": true }`). The first poll only
//! fills it, so a new trigger doesn't fire on every PR already open. A PR the cursor hasn't seen is one event (key
//! `pr:<n>:opened`, or `pr:<n>:draft` while it is a draft). A draft the cursor holds that isn't one any more is one
//! more (`pr:<n>:ready`, with `ready: true`), so `match: { draft: false }` reviews a PR once, when it's ready.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use wisp_automations_api::TriggerEvent;

use crate::pr::payload_of;

/// The PRs opened (or made ready) since `cursor`, one event each, and the new cursor (the PRs open now).
pub fn created_events(stdout: &str, cursor: &Value, at: i64, me: &str) -> Result<(Vec<TriggerEvent>, Value), String> {
    let prs: Vec<Value> = serde_json::from_str(if stdout.trim().is_empty() { "[]" } else { stdout })
        .map_err(|e| format!("gh pr list said something unexpected: {e}"))?;
    let before: Option<BTreeMap<String, bool>> = cursor.is_object().then(|| serde_json::from_value(cursor.clone()).ok()).flatten();
    let mut next = BTreeMap::new();
    let mut out = Vec::new();
    for p in &prs {
        let n = p.get("number").and_then(Value::as_u64).unwrap_or(0);
        if n == 0 {
            continue;
        }
        let draft = p.get("isDraft").and_then(Value::as_bool).unwrap_or(false);
        if let Some(b) = &before {
            let (key, ready) = match b.get(&n.to_string()) {
                None if draft => ("draft", false),
                None => ("opened", false),
                Some(true) if !draft => ("ready", true),
                Some(_) => ("", false),
            };
            if !key.is_empty() {
                let mut payload = payload_of(p, me);
                payload["ready"] = json!(ready);
                let title = p.get("title").and_then(Value::as_str).unwrap_or_default();
                let what = match key {
                    "draft" => "opened as a draft",
                    "ready" => "ready for review",
                    _ => "opened",
                };
                out.push(TriggerEvent {
                    on: "pr.created".into(),
                    key: format!("pr:{n}:{key}"),
                    at,
                    summary: format!("#{n} {what}: {title}"),
                    payload,
                    ..TriggerEvent::default()
                });
            }
        }
        next.insert(n.to_string(), draft);
    }
    Ok((out, serde_json::to_value(next).unwrap_or_default()))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::assert_is_empty)]
mod tests {
    use super::*;
    use crate::pr::webhook_events;

    fn pr(n: u64, draft: bool, author: &str) -> Value {
        json!({ "number": n, "title": format!("PR {n}"), "url": format!("https://github.com/acme/app/pull/{n}"),
            "author": { "login": author, "is_bot": false }, "isDraft": draft, "baseRefName": "main", "headRefName": "feat",
            "labels": [{ "name": "api" }], "additions": 30, "deletions": 5, "changedFiles": 2,
            "files": [{ "path": "src/a.rs" }, { "path": "README.md" }], "isCrossRepository": false })
    }
    fn list(prs: &[Value]) -> String {
        Value::Array(prs.to_vec()).to_string()
    }

    #[test]
    fn a_pr_anyone_opens_fires_once_and_the_first_poll_only_fills_the_cursor() {
        let (first, c) = created_events(&list(&[pr(1, false, "lena")]), &Value::Null, 0, "omar").unwrap();
        assert!(first.is_empty(), "#1 was open before the trigger existed");
        let (evs, c) = created_events(&list(&[pr(1, false, "lena"), pr(2, false, "sam")]), &c, 1, "omar").unwrap();
        assert_eq!(evs.len(), 1);
        let e = &evs[0];
        assert_eq!((e.on.as_str(), e.key.as_str(), e.summary.as_str()), ("pr.created", "pr:2:opened", "#2 opened: PR 2"));
        let p = &e.payload;
        assert_eq!((p["number"].as_u64(), p["author"].as_str(), p["me"].as_str()), (Some(2), Some("sam"), Some("omar")));
        assert_eq!((p["size"].as_u64(), p["draft"].as_bool(), p["ready"].as_bool()), (Some(35), Some(false), Some(false)));
        assert_eq!(p["paths"], json!(["src/a.rs", "README.md"]));
        assert!(p.get("reviewer").is_none(), "no one was asked: it's not a review request");
        let (again, _) = created_events(&list(&[pr(1, false, "lena"), pr(2, false, "sam")]), &c, 2, "omar").unwrap();
        assert!(again.is_empty(), "still open: nothing new");
    }

    #[test]
    fn a_draft_fires_as_a_draft_then_again_once_ready() {
        let (_, c) = created_events("[]", &Value::Null, 0, "").unwrap();
        let (d, c) = created_events(&list(&[pr(4, true, "lena")]), &c, 1, "").unwrap();
        assert_eq!((d[0].key.as_str(), d[0].payload["draft"].as_bool()), ("pr:4:draft", Some(true)));
        let (still, c) = created_events(&list(&[pr(4, true, "lena")]), &c, 2, "").unwrap();
        assert!(still.is_empty());
        let (r, c) = created_events(&list(&[pr(4, false, "lena")]), &c, 3, "").unwrap();
        assert_eq!(
            (r[0].key.as_str(), r[0].payload["draft"].as_bool(), r[0].payload["ready"].as_bool()),
            ("pr:4:ready", Some(false), Some(true))
        );
        assert_eq!(r[0].summary, "#4 ready for review: PR 4");
        // back to draft and ready again: the same key, so the engine's dedupe holds it
        let (back, c) = created_events(&list(&[pr(4, true, "lena")]), &c, 4, "").unwrap();
        assert!(back.is_empty());
        let (r2, _) = created_events(&list(&[pr(4, false, "lena")]), &c, 5, "").unwrap();
        assert_eq!(r2[0].key, "pr:4:ready");
    }

    #[test]
    fn gh_saying_nonsense_is_an_error_and_nothing_is_nothing() {
        assert!(created_events("not json", &json!({}), 1, "").is_err());
        assert!(created_events("", &json!({}), 1, "").unwrap().0.is_empty());
    }

    /// A hub's App: `opened` and `ready_for_review` are the poll's own events, same keys, so one fires a trigger once.
    #[test]
    fn an_opened_or_ready_webhook_is_the_polls_event() {
        let hook = |action: &str, draft: bool| {
            json!({ "action": action, "repository": { "full_name": "acme/app" }, "pull_request": {
                "number": 9, "title": "Retry uploads", "html_url": "https://github.com/acme/app/pull/9", "draft": draft,
                "user": { "login": "ada", "type": "User" }, "base": { "ref": "main", "repo": { "full_name": "acme/app" } },
                "head": { "ref": "retry", "repo": { "full_name": "ada/app" } }, "additions": 10, "deletions": 2, "changed_files": 1 } })
        };
        let opened = webhook_events(&hook("opened", false), 5);
        assert_eq!(opened.len(), 1, "{opened:?}");
        let e = &opened[0];
        assert_eq!((e.on.as_str(), e.key.as_str()), ("pr.created", "pr:9:opened"));
        assert_eq!((e.payload["repo"].as_str(), e.payload["author"].as_str()), (Some("acme/app"), Some("ada")));
        assert_eq!((e.payload["fork"].as_bool(), e.payload["size"].as_u64()), (Some(true), Some(12)));
        assert_eq!(webhook_events(&hook("opened", true), 5)[0].key, "pr:9:draft");
        assert_eq!(webhook_events(&hook("reopened", false), 5)[0].key, "pr:9:opened");
        let ready = webhook_events(&hook("ready_for_review", false), 6);
        assert_eq!((ready[0].key.as_str(), ready[0].payload["ready"].as_bool()), ("pr:9:ready", Some(true)));
        assert!(webhook_events(&hook("synchronize", false), 7).is_empty());
        assert!(webhook_events(&hook("closed", false), 7).is_empty());
    }
}
