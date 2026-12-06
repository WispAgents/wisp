//! A live guest link's rules, without IO (ADR-0181): what a guest sees of a task (built from `runtime.turns` and
//! `runtime.activity` as JSON, then scrubbed), what a guest may send, and how a Request is decided.
//!
//! The link's state lives on the task, `ext["wisp.share.guest"]` ([`Slot`]): the live link (never its URL or token)
//! and the Requests. Every client sees it as the task changes.

use serde_json::{Value, json};
pub use wisp_share_api::guest::*;

use crate::{Scrub, scrub_text};

/// What a Sent Request's turn starts with, so the turn says whose words they were.
pub const PREFIX: &str = "Guest: ";
/// Turns a guest's page shows (the latest).
pub const TURNS_SHOWN: usize = 50;
/// Steps a turn shows (the latest).
pub const STEPS_SHOWN: usize = 40;

/// The turn a Sent Request runs.
pub fn prompt_of(text: &str) -> String {
    format!("{PREFIX}{text}")
}

/// A guest's message from its JSON body (`{text}`).
pub fn text_of(body: &[u8]) -> String {
    serde_json::from_slice::<Value>(body).ok().and_then(|v| v.get("text").and_then(Value::as_str).map(str::to_owned)).unwrap_or_default()
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

/// An answer's words without its ```` ```wisp ```` blocks (the app draws them as cards; the guest's page would show
/// their raw JSON).
pub fn without_blocks(text: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for line in text.lines() {
        let t = line.trim_start();
        if !inside && t.starts_with("```wisp") {
            inside = true;
        } else if inside {
            inside = !t.starts_with("```");
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    out.trim().to_owned()
}

/// One line for a step a guest sees: a tool's label (its short target), never its input or output.
fn step_line(item: &Value) -> Option<String> {
    if s(item, "kind") != "tool" {
        return None;
    }
    let label = s(item, "label").trim();
    let line = if label.is_empty() { s(item, "tool").to_owned() } else { label.to_owned() };
    (!line.is_empty()).then(|| line.chars().take(160).collect())
}

/// One turn as a guest sees it, scrubbed: who sent it, the prompt, its status, the answer's text and one line per
/// step. `steps` is `runtime.activity`'s page as JSON (its `items`).
pub fn turn_view(turn: &Value, steps: &Value, sc: &Scrub) -> Value {
    let prompt = s(turn, "prompt");
    let (from, prompt) = match prompt.strip_prefix(PREFIX) {
        Some(p) => ("guest", p),
        None => ("owner", prompt),
    };
    let lines: Vec<String> = steps.get("items").and_then(Value::as_array).into_iter().flatten().filter_map(step_line).collect();
    let skip = lines.len().saturating_sub(STEPS_SHOWN);
    let mut red = Vec::new();
    let mut clean = |t: &str| scrub_text(t, sc, "guest", &mut red);
    json!({
        "id": s(turn, "id"),
        "from": from,
        "prompt": clean(prompt),
        "status": s(turn, "status"),
        "text": clean(&without_blocks(s(turn, "text"))),
        "steps": lines[skip..].iter().map(|l| clean(l)).collect::<Vec<_>>(),
        "more": skip,
    })
}

/// What the guest's page shows of the task: its title (scrubbed), whether it runs, the latest turns, and this link's
/// own Requests (never another link's).
pub fn page_view(title: &str, running: bool, turns: Vec<Value>, slot: &Slot, link: &str, owner: &str, sc: &Scrub) -> Value {
    let skip = turns.len().saturating_sub(TURNS_SHOWN);
    let mine: Vec<Value> = slot
        .requests
        .iter()
        .filter(|r| r.link == link)
        .map(|r| json!({ "id": r.id, "text": r.text, "at": r.at, "state": r.state }))
        .collect();
    json!({
        "title": scrub_text(title, sc, "guest", &mut Vec::new()),
        "running": running,
        "owner": owner,
        "turns": turns.into_iter().skip(skip).collect::<Vec<_>>(),
        "requests": mine,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn link(now: i64) -> Link {
        Link { id: "g1".into(), hash: "h".into(), made_at: now, expires_at: now + LIFE_MS, opened_at: None, ended_at: None, ended: None }
    }

    #[test]
    fn an_expired_link_opens_nothing() {
        let slot = Slot { link: Some(link(0)), requests: vec![] };
        assert!(slot.live_link("h", LIFE_MS - 1).is_some());
        assert!(slot.live_link("h", LIFE_MS).is_none(), "past its day");
        assert!(slot.live_link("other", 0).is_none(), "another token");
        let mut late = slot.clone();
        assert!(late.end(Ended::Stopped, LIFE_MS + 5));
        assert_eq!(late.link.unwrap().ended, Some(Ended::Expired), "ended after its day reads as expired");
    }

    #[test]
    fn a_link_ended_here_is_refused_whatever_the_grid_says() {
        let mut slot = Slot { link: Some(link(0)), requests: vec![] };
        assert!(slot.end(Ended::Archived, 10));
        assert!(slot.live_link("h", 11).is_none());
        assert!(!slot.end(Ended::Stopped, 12), "ended once");
        assert_eq!(slot.link.unwrap().ended, Some(Ended::Archived));
    }

    #[test]
    fn guest_messages_are_bounded() {
        let mut slot = Slot { link: Some(link(0)), requests: vec![] };
        assert_eq!(slot.ask("g1", "   ", "r".into(), 1).unwrap_err().0, 400);
        assert_eq!(slot.ask("g1", &"x".repeat(TEXT_MAX + 1), "r".into(), 1).unwrap_err().0, 400);
        assert!(slot.ask("g1", &"é".repeat(TEXT_MAX), "r0".into(), 1).is_ok(), "4 000 characters, not bytes");
        for i in 1..WAITING_MAX {
            slot.ask("g1", "hi", format!("r{i}"), 1).unwrap();
        }
        assert_eq!(slot.ask("g1", "one more", "x".into(), 1).unwrap_err().0, 429);
        assert!(slot.ask("g2", "another link's", "y".into(), 1).is_ok(), "counted per link");
        assert_eq!(slot.ask("g1", "  trimmed  ", "z".into(), 1).map(|r| r.text).unwrap_err().0, 429);
    }

    #[test]
    fn a_request_is_decided_once() {
        let mut slot = Slot::default();
        slot.ask("g1", "log the IP", "r1".into(), 5).unwrap();
        assert_eq!(slot.decide("r1", "sent", 6).as_deref(), Some("log the IP"));
        assert_eq!(slot.decide("r1", "sent", 7), None, "nothing runs twice");
        assert_eq!(slot.decide("r1", "dismissed", 7), None);
        assert_eq!(slot.decide("nope", "sent", 7), None);
        assert_eq!(slot.requests[0].decided_at, Some(6));
        assert_eq!(prompt_of("log the IP"), "Guest: log the IP");
    }

    #[test]
    fn a_guest_message_waits_while_a_turn_runs() {
        // a Request is only a row: what's running is never touched by one; Send is what runs it
        let mut slot = Slot { link: Some(link(0)), requests: vec![] };
        let r = slot.ask("g1", "also cover /reset", "r1".into(), 3).unwrap();
        assert_eq!((r.state.as_str(), slot.waiting()), ("waiting", 1));
        assert!(slot.end(Ended::Stopped, 4));
        assert_eq!(slot.waiting(), 1, "ending the link dismisses nothing");
    }

    #[test]
    fn the_guest_sees_the_task_redacted() {
        let sc = Scrub { project: "/Users/ada/acme".into(), home: "/Users/ada".into(), ..Scrub::default() };
        let turn = json!({ "id": "t1", "prompt": "Guest: read /Users/ada/acme/.env", "status": "done",
            "text": "key sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789 in /Users/ada/acme/src" });
        let steps = json!({ "items": [
            { "kind": "tool", "tool": "read", "label": "Read /Users/ada/acme/src/a.ts", "output": "SECRET OUTPUT" },
            { "kind": "text", "text": "thinking aloud" },
            { "kind": "tool_output", "callId": "c", "text": "more output" },
        ]});
        let v = turn_view(&turn, &steps, &sc);
        let all = v.to_string();
        assert_eq!(v["from"], "guest");
        assert_eq!(v["prompt"], "read <project>/.env");
        assert!(!all.contains("sk-ant") && !all.contains("/Users/ada"), "{all}");
        assert!(!all.contains("SECRET OUTPUT") && !all.contains("more output") && !all.contains("thinking aloud"), "{all}");
        assert_eq!(v["steps"], json!(["Read <project>/src/a.ts"]));
    }

    #[test]
    fn a_guest_sees_an_answer_without_its_wisp_blocks() {
        let turn = json!({ "id": "t1", "prompt": "fix it", "status": "done",
            "text": "Fixed it.\n\n```wisp\n{\"blocks\":[\n  {\"type\":\"diff\",\"file\":\"math.js\"}\n]}\n```\n\nDone.\n```js\nkeep()\n```" });
        let v = turn_view(&turn, &Value::Null, &Scrub::default());
        assert_eq!(v["text"], "Fixed it.\n\n\nDone.\n```js\nkeep()\n```");
        assert_eq!(without_blocks("```wisp\n{}"), "", "an unclosed block hides the rest, as the app does");
    }

    #[test]
    fn a_guest_sees_only_its_own_links_requests_and_the_latest_turns() {
        let mut slot = Slot::default();
        slot.ask("old", "from the replaced link", "r1".into(), 1).unwrap();
        slot.ask("g1", "mine", "r2".into(), 2).unwrap();
        let turns: Vec<Value> = (0..60).map(|i| json!({ "id": i })).collect();
        let v = page_view("Fix /Users/ada/x", true, turns, &slot, "g1", "ada", &Scrub { home: "/Users/ada".into(), ..Scrub::default() });
        assert_eq!(v["requests"].as_array().unwrap().len(), 1);
        assert_eq!(v["requests"][0]["text"], "mine");
        assert_eq!(v["turns"].as_array().unwrap().len(), TURNS_SHOWN);
        assert_eq!(v["turns"][0]["id"], 10);
        assert_eq!(v["title"], "Fix ~/x");
    }

    #[test]
    fn a_slot_reads_back_what_it_wrote() {
        let mut slot = Slot { link: Some(link(7)), requests: vec![] };
        slot.ask("g1", "hi", "r1".into(), 8).unwrap();
        let v = serde_json::to_value(&slot).unwrap();
        assert_eq!(Slot::of(&v), slot);
        assert_eq!(Slot::of(&Value::Null), Slot::default());
        assert_eq!(text_of(br#"{"text":"yo"}"#), "yo");
        assert_eq!(text_of(b"not json"), "");
    }
}
