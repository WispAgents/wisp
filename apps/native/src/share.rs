//! Sharing a task: a link to what it is, a live link for one guest, and a link someone sent you.

use rune::{TextEdit, Tx};
use serde_json::{Value, json};
use wisp_view::model::s;

use crate::link::{For, Then};
use crate::state::{App, now_ms};

/// Nothing to misread: no i, l, o, 0 or 1.
const LETTERS: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
/// The most a passkey can hold.
pub const PASSKEY_MAX: usize = 128;

/// The card of the task being shared.
#[derive(Debug, Default, Clone)]
#[allow(clippy::struct_excessive_bools)]
pub struct Sharing {
    pub task: String,
    /// the live link for a guest, instead of a link to a copy
    pub live: bool,
    /// what you picked; until then it's as the link is
    pub locked: Option<bool>,
    pub key: TextEdit,
    pub work: bool,
    pub busy: bool,
    pub bad: String,
    /// what just happened, in words
    pub said: String,
    /// asked once more before the link stops working
    pub stopping: bool,
}

/// A link someone sent, found in the new task's box.
#[derive(Debug, Default, Clone)]
pub struct Sent {
    pub url: String,
    pub key: TextEdit,
    pub busy: bool,
    pub bad: String,
    /// it opens with a passkey only
    pub locked: bool,
    /// what came: `{card, content, verified}`
    pub got: Option<Value>,
}

/// The first share link in the words: `<grid>/s/<16 letters>`.
#[must_use]
pub fn link_in(words: &str) -> Option<&str> {
    words.match_indices("http").find_map(|(at, _)| {
        let rest = &words[at..];
        let end = rest.find(|c: char| c.is_whitespace() || matches!(c, '"' | ')' | '>')).unwrap_or(rest.len());
        let url = rest[..end].trim_end_matches(['.', ',', ';', '/']);
        let (host, id) = url.split_once("://").and_then(|(_, r)| r.split_once("/s/"))?;
        let fine = !host.is_empty() && !host.contains('/') && id.len() == 16;
        (fine && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))).then_some(url)
    })
}

/// The words without the link.
#[must_use]
pub fn without(words: &str, link: &str) -> String {
    words.replacen(&format!("{link}/"), "", 1).replacen(link, "", 1).trim().to_owned()
}

/// Twelve letters in fours, from random bytes.
#[must_use]
pub fn passkey(from: [u8; 12]) -> String {
    let l: Vec<char> = from.iter().map(|b| char::from(LETTERS[usize::from(*b) % LETTERS.len()])).collect();
    l.chunks(4).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join("-")
}

/// What goes with it, in one line.
#[must_use]
pub fn goes(p: &Value, work: bool) -> String {
    let n = |v: Option<&Value>| v.and_then(Value::as_array).map_or(0, Vec::len);
    let some = |n: usize, one: &str, many: &str| match n {
        0 => None,
        1 => Some(format!("1 {one}")),
        n => Some(format!("{n} {many}")),
    };
    let b = p.get("bundle");
    let mut v = vec!["What you asked".to_owned()];
    v.extend(some(n(b.and_then(|b| b.pointer("/spec/steps"))), "more message", "more messages"));
    if work {
        v.extend(some(n(b.and_then(|b| b.pointer("/report/answers"))), "answer", "answers"));
        v.extend(some(n(b.and_then(|b| b.pointer("/report/files"))), "file's name", "files' names"));
    }
    if v.len() > 1 {
        let last = v.pop().unwrap_or_default();
        return format!("{} and {last}", v.join(", "));
    }
    v.concat()
}

/// What is taken out before it goes, the same thing once with how often: what kind, what it was, what it becomes.
#[must_use]
pub fn hidden(p: &Value, work: bool) -> Vec<(String, String, usize)> {
    let mut out: Vec<(String, String, usize)> = Vec::new();
    for r in p.get("redactions").and_then(Value::as_array).into_iter().flatten() {
        let at = s(r, "at");
        if !work && (at.starts_with("report") || at.starts_with("history")) {
            continue;
        }
        let kind = match s(r, "kind") {
            "secret" => "A secret",
            "env" => "An environment value",
            "path" => "Your folder",
            "name" => "Another task",
            _ => "Taken out",
        };
        match out.iter_mut().find(|x| x.0 == kind && x.1 == s(r, "was")) {
            Some(x) => x.2 += 1,
            None => out.push((kind.to_owned(), s(r, "was").to_owned(), 1)),
        }
    }
    out
}

/// Whether a guest link still opens.
#[must_use]
pub fn live(link: &Value, now: i64) -> bool {
    link.get("expiresAt").and_then(Value::as_i64).is_some_and(|t| now < t) && s(link, "ended").is_empty()
}

/// "ends in 23 hours"
#[must_use]
pub fn ends_in(at: i64, now: i64) -> String {
    let m = (at - now).max(0) / 60_000;
    match m {
        0..=1 => "Ends in a minute".to_owned(),
        2..=89 => format!("Ends in {m} minutes"),
        _ => format!("Ends in {} hours", (m + 30) / 60),
    }
}

impl App {
    /// One of your own tasks on this wisp: not a helper's, nor one on another computer.
    #[must_use]
    pub fn can_share(&self, id: &str) -> bool {
        self.machine_of(id).is_none()
            && self.task(id).is_some_and(|t| {
                s(t, "agent") != "wisp"
                    && s(t, "parentId").is_empty()
                    && s(t, "kind").is_empty()
                    && t.get("turnCount").and_then(Value::as_i64).unwrap_or(0) > 0
                    && !t.get("delegated").is_some_and(|d| !d.is_null() && d != &json!(false))
            })
    }

    pub fn share(&mut self, id: &str, live: bool) {
        self.sharing = Some(Sharing { task: id.to_owned(), live, ..Sharing::default() });
        self.card = Some(crate::ui::Card::Share);
        self.read(&share_key(id), "share.preview", json!({ "id": id, "level": "report" }));
        self.read(&guest_key(id), "share.guestOf", json!({ "session": id }));
    }

    #[must_use]
    pub fn share_open(&self) -> Option<&Sharing> {
        self.sharing.as_ref().filter(|_| self.card == Some(crate::ui::Card::Share))
    }

    /// Whether the link this task has opens with a passkey.
    fn was_locked(&self, id: &str) -> bool {
        self.got(&share_key(id)).pointer("/shared/locked") == Some(&json!(true))
    }

    /// Whether it opens with a passkey is the link's own until you say otherwise.
    #[must_use]
    pub fn share_locked(&self, x: &Sharing) -> bool {
        x.locked.unwrap_or_else(|| self.was_locked(&x.task))
    }

    pub fn share_locks(&mut self, on: bool) {
        let kept = self.sharing.as_ref().is_some_and(|x| self.was_locked(&x.task));
        if let Some(x) = &mut self.sharing {
            (x.locked, x.said) = (Some(on), String::new());
            if on && !kept && x.key.text.is_empty() {
                let mut b = [0u8; 12];
                // a passkey nobody can guess, or none offered at all
                if getrandom::fill(&mut b).is_ok() {
                    x.key = TextEdit::new(passkey(b));
                }
            }
        }
    }

    /// Makes the link, or brings it up to what the task is now.
    pub fn share_go(&mut self) {
        let Some((locked, had)) = self.sharing.as_ref().map(|x| (self.share_locked(x), self.was_locked(&x.task))) else { return };
        let Some(x) = self.sharing.as_mut().filter(|x| !x.busy) else { return };
        let id = x.task.clone();
        let mut a = json!({ "session": id, "work": x.work });
        let typed: String = x.key.text.trim().chars().take(PASSKEY_MAX).collect();
        if !locked {
            a["passkey"] = json!("");
        } else if !typed.is_empty() {
            a["passkey"] = json!(typed);
        } else if !had {
            "Give it a passkey first".clone_into(&mut x.bad);
            return;
        }
        (x.busy, x.bad, x.said) = (true, String::new(), String::new());
        let of = id.clone();
        self.link.cmd("share.create", a, For::Then(Then::new(move |me: &mut Self, r| me.shared(&of, locked, r))));
    }

    fn shared(&mut self, id: &str, locked: bool, r: Result<Value, String>) {
        let Some(x) = self.sharing.as_mut().filter(|x| x.task == id) else { return };
        x.busy = false;
        match r {
            Ok(v) => {
                // who sent it already has it: only a new one has to be sent
                x.locked = None;
                x.said = if locked { "Copied. Send the passkey separately.".to_owned() } else { "Copied".to_owned() };
                self.clip = Some(s(&v, "url").to_owned());
                self.reread(&[share_key(id)]);
            }
            Err(e) => x.bad = e,
        }
    }

    /// The link stops opening: asked once more, since who has it loses it.
    pub fn share_stop(&mut self) {
        let Some(x) = &mut self.sharing else { return };
        if !x.stopping {
            x.stopping = true;
            return;
        }
        let (id, live) = (x.task.clone(), x.live);
        (x.busy, x.stopping, x.said, x.bad) = (true, false, String::new(), String::new());
        let cmd = if live { "share.guestStop" } else { "share.stop" };
        self.link.cmd(
            cmd,
            json!({ "session": id }),
            For::Then(Then::new(move |me: &mut Self, r: Result<Value, String>| {
                if let Some(x) = me.sharing.as_mut().filter(|x| x.task == id) {
                    x.busy = false;
                    match r {
                        Ok(_) => "The link no longer opens".clone_into(&mut x.said),
                        Err(e) => x.bad = e,
                    }
                }
                me.reread(&[share_key(&id), guest_key(&id)]);
            })),
        );
    }

    /// A link one guest can watch the task through for a day; a new one ends the one before.
    pub fn guest_go(&mut self) {
        let Some(x) = &mut self.sharing else { return };
        if x.busy {
            return;
        }
        (x.busy, x.bad, x.said) = (true, String::new(), String::new());
        let id = x.task.clone();
        self.link.cmd("share.guest", json!({ "session": id }), For::Then(Then::new(move |me: &mut Self, r| me.shared_live(&id, r))));
    }

    fn shared_live(&mut self, id: &str, r: Result<Value, String>) {
        let Some(x) = self.sharing.as_mut().filter(|x| x.task == id) else { return };
        x.busy = false;
        match r {
            Ok(v) => {
                "Copied".clone_into(&mut x.said);
                self.clip = Some(s(&v, "url").to_owned());
                self.reread(&[guest_key(id)]);
            }
            Err(e) => x.bad = e,
        }
    }

    /// This computer on the grid, so a guest's link can reach it.
    pub fn share_reach(&mut self) {
        let Some(x) = self.sharing.as_mut().filter(|x| !x.busy) else { return };
        (x.busy, x.bad) = (true, String::new());
        self.link.cmd(
            "grid-client.computer",
            json!({ "on": true }),
            For::Then(Then::new(|me: &mut Self, r: Result<Value, String>| {
                if let Some(x) = &mut me.sharing {
                    x.busy = false;
                    x.bad = r.err().unwrap_or_default();
                }
                me.reread(&["guest:".to_owned()]);
            })),
        );
    }

    /// Guest links are off until you turn them on.
    pub fn guests_on(&mut self) {
        self.set("share.guestLinks", &json!(true));
    }

    /// The live link's row on the task, while it opens.
    #[must_use]
    pub fn guest_of(&self, id: &str) -> Option<&Value> {
        self.task(id)?.get("ext")?.get("wisp.share.guest")?.get("link").filter(|l| live(l, now_ms()))
    }

    /// What guests sent that nobody answered yet: its id, its words.
    #[must_use]
    pub fn guest_asks(&self, id: &str) -> Vec<(String, String)> {
        let all = self.task(id).and_then(|t| t.get("ext")?.get("wisp.share.guest")?.get("requests")?.as_array());
        all.into_iter()
            .flatten()
            .filter(|r| s(r, "state") == "waiting" && !self.answered.contains(s(r, "id")))
            .map(|r| (s(r, "id").to_owned(), s(r, "text").to_owned()))
            .collect()
    }

    /// Sends a guest's words to the agent, or lets them go. Gone at once; back if it's refused.
    pub fn guest_says(&mut self, task: &str, ask: &str, send: bool) {
        self.answered.insert(ask.to_owned());
        let cmd = if send { "share.requestSend" } else { "share.requestDismiss" };
        let own = ask.to_owned();
        self.link.cmd(
            cmd,
            json!({ "session": task, "id": ask }),
            For::Then(Then::new(move |me: &mut Self, r| {
                if let Err(e) = r {
                    me.answered.remove(&own);
                    me.say(e);
                }
            })),
        );
    }

    /// A share link in the new task's box: who sent it and what's in it, over the box.
    pub fn look_for_link(&mut self) {
        if !self.starts() {
            return;
        }
        let words = self.drafts.get(self.draft_key()).map_or("", |d| d.text.as_str());
        let url = link_in(words).unwrap_or_default().to_owned();
        if url == self.sent.as_ref().map_or("", |x| x.url.as_str()) {
            return;
        }
        if url.is_empty() {
            self.sent = None;
            return;
        }
        self.sent = Some(Sent { url, ..Sent::default() });
        self.fetch_sent();
    }

    pub fn fetch_sent(&mut self) {
        let Some(x) = &mut self.sent else { return };
        (x.busy, x.bad) = (true, String::new());
        let (url, key) = (x.url.clone(), x.key.text.trim().to_owned());
        let mut a = json!({ "link": url });
        if !key.is_empty() {
            a["password"] = json!(key);
        }
        self.link.cmd(
            "grid-client.fetch",
            a,
            For::Then(Then::new(move |me: &mut Self, r: Result<Value, String>| {
                let Some(x) = me.sent.as_mut().filter(|x| x.url == url) else { return };
                x.busy = false;
                match r {
                    Ok(v) => (x.got, x.locked) = (Some(v), false),
                    Err(e) if e.to_lowercase().contains("password") => {
                        x.locked = true;
                        x.bad = if key.is_empty() { String::new() } else { "That passkey doesn't open it".to_owned() };
                    }
                    Err(e) => x.bad = e,
                }
            })),
        );
    }

    /// Its words in the box, yours after them: read them, change them, and send them with your own agent.
    pub fn use_sent(&mut self, tx: &mut Tx) {
        let Some(x) = self.sent.take() else { return };
        let words = self.drafts.get(self.draft_key()).map_or_else(String::new, |d| without(&d.text, &x.url));
        let asks = x.got.as_ref().map_or_else(String::new, asked);
        self.write([asks, words].iter().filter(|w| !w.is_empty()).cloned().collect::<Vec<_>>().join("\n\n").as_str());
        tx.focus("prompt", false);
    }

    /// A task of its own here, with as much of the conversation as was shared.
    pub fn keep_sent(&mut self) {
        let Some(x) = self.sent.take() else { return };
        let bundle = x.got.as_ref().and_then(|g| g.get("content")).cloned().unwrap_or_default();
        self.write("");
        let cwd = self.new_args("")["cwd"].as_str().unwrap_or_default().to_owned();
        self.say("Importing it".to_owned());
        let from = self.page.clone();
        self.then("", "share.import", json!({ "bundle": bundle, "cwd": cwd }), move |a, r| match r {
            Ok(v) => a.came(0, &from, v.pointer("/session/id").and_then(Value::as_str).unwrap_or_else(|| s(&v, "id"))),
            Err(e) => {
                a.sent.get_or_insert(x);
                a.say(e);
            }
        });
    }
}

/// Everything they asked: the first message and the ones after it.
#[must_use]
pub fn asked(got: &Value) -> String {
    let spec = got.pointer("/content/spec");
    let first = spec.map_or("", |x| s(x, "prompt"));
    let more = spec.and_then(|x| x.get("steps")).and_then(Value::as_array).into_iter().flatten();
    let more = more.map(|x| x.as_str().unwrap_or_else(|| if s(x, "prompt").is_empty() { s(x, "text") } else { s(x, "prompt") }));
    std::iter::once(first).chain(more).filter(|x| !x.is_empty()).collect::<Vec<_>>().join("\n\n")
}

#[must_use]
pub fn share_key(id: &str) -> String {
    format!("share:{id}")
}

#[must_use]
pub fn guest_key(id: &str) -> String {
    format!("guest:{id}")
}

#[cfg(test)]
mod tests {
    use super::{asked, ends_in, goes, hidden, link_in, live, passkey, without};
    use serde_json::json;

    #[test]
    fn a_share_link_is_found_wherever_it_stands() {
        let l = "https://grid.trywisp.dev/s/AbCd-fGh_jKlMn12";
        assert_eq!(link_in(&format!("look: {l}, then fix it")), Some(l));
        assert_eq!(link_in(&format!("{l}/")), Some(l));
        assert_eq!(
            link_in("http://a http://wisp.localhost:8080/s/AbCd-fGh_jKlMn12."),
            Some("http://wisp.localhost:8080/s/AbCd-fGh_jKlMn12")
        );
        for no in ["https://grid.trywisp.dev/s/short", "https://x.dev/a/s/AbCd-fGh_jKlMn12", "s/AbCd-fGh_jKlMn12", "http", ""] {
            assert_eq!(link_in(no), None, "{no}");
        }
        assert_eq!(without(&format!("{l}/ then fix it"), l), "then fix it");
    }

    #[test]
    fn a_passkey_reads_out_loud() {
        let k = passkey([0, 30, 31, 255, 4, 5, 6, 7, 8, 9, 10, 11]);
        assert_eq!(k.len(), 14);
        assert!(k.chars().all(|c| c == '-' || !"ilo01".contains(c)));
    }

    #[test]
    fn it_says_what_goes_and_what_is_taken_out() {
        let p = json!({
            "bundle": { "spec": { "prompt": "x", "steps": [1, 2] }, "report": { "answers": [1], "files": ["a", "b"] } },
            "redactions": [
                { "kind": "path", "at": "spec/prompt", "was": "/Users/…" }, { "kind": "path", "at": "report/1", "was": "/Users/…" },
                { "kind": "secret", "at": "report/answers/0", "was": "sk-…a1b2" }
            ]
        });
        assert_eq!(goes(&p, false), "What you asked and 2 more messages");
        assert_eq!(goes(&p, true), "What you asked, 2 more messages, 1 answer and 2 files' names");
        assert_eq!(hidden(&p, false), [("Your folder".to_owned(), "/Users/…".to_owned(), 1)]);
        assert_eq!(hidden(&p, true)[0].2, 2);
        assert_eq!(goes(&json!({}), true), "What you asked");
    }

    #[test]
    fn a_guest_link_lives_until_it_ends() {
        assert!(live(&json!({ "expiresAt": 10 }), 9));
        assert!(!live(&json!({ "expiresAt": 10 }), 10));
        assert!(!live(&json!({ "expiresAt": 10, "ended": "stopped" }), 9));
        assert_eq!(ends_in(86_400_000, 0), "Ends in 24 hours");
        assert_eq!(ends_in(300_000, 0), "Ends in 5 minutes");
    }

    #[test]
    fn what_they_asked_is_every_message() {
        let g = json!({ "content": { "spec": { "prompt": "one", "steps": ["two", { "prompt": "three" }, { "text": "four" }] } } });
        assert_eq!(asked(&g), "one\n\ntwo\n\nthree\n\nfour");
    }
}
