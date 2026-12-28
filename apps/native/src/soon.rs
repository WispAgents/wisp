//! What you say on a task is in its conversation as you press, before the wisp has it. The turn it becomes takes its place.

use rune::Tx;
use serde_json::{Value, json};
use wisp_view::model::{Transcript, s};

use crate::link::For;
use crate::state::{App, Page, Turn, now_ms, read_turn};

/// A message the wisp hasn't made a turn of yet.
#[derive(Debug)]
pub struct Soon {
    /// the send it was
    n: u64,
    task: String,
    /// the turn it comes after, and the question it answers
    after: i64,
    ask: Option<String>,
    turn: Turn,
}

impl App {
    /// What was just said on this task, while nothing has come of it yet.
    #[must_use]
    pub fn just_said(&self, id: &str) -> Option<&Turn> {
        let x = self.past.soon.iter().find(|x| x.task == id)?;
        let asks = || self.open_of(id).and_then(Transcript::ask).map(|a| a.id.clone());
        (self.last_idx(id) == x.after && (x.ask.is_none() || x.ask == asks())).then_some(&x.turn)
    }

    /// What was just said answers the question it stopped to ask.
    #[must_use]
    pub fn just_answered(&self, id: &str) -> bool {
        self.just_said(id).is_some() && self.past.soon.iter().any(|x| x.task == id && x.ask.is_some())
    }

    /// Which answer to this turn's question you took, by its name: empty when you said something else, nothing while it
    /// still waits for you.
    #[must_use]
    pub fn picked<'a>(&self, id: &str, turn: &Turn, q: &'a Value) -> Option<&'a str> {
        let all = self.turns_of(id);
        let said = if turn.waits(q, all) {
            self.just_said(id)?
        } else {
            let Some(said) = all.iter().filter(|t| t.idx > turn.idx && t.replies).min_by_key(|t| t.idx) else { return Some("") };
            said
        };
        let words = crate::ui::task::asked_words(said);
        let mut options = q.get("options").and_then(Value::as_array).into_iter().flatten();
        Some(options.find(|o| crate::ui::blocks::reply_of(o).trim() == words.trim()).map_or("", |o| s(o, "label")))
    }

    fn last_idx(&self, id: &str) -> i64 {
        self.turns_of(id).last().map_or(-1, |t| t.idx)
    }

    /// Shows it at once. A task at work has a queue for it, and one that isn't open no place: it's a line over the box there.
    pub(crate) fn say_soon(&mut self, id: &str, text: &str, files: &[Value], ask: Option<&str>) {
        let works = self.task(id).is_none_or(|t| s(t, "state") == "running");
        if works || self.just_said(id).is_some() || self.open_of(id).is_none() {
            return self.off(id, text);
        }
        let run = self.run_of(id);
        let after = self.last_idx(id);
        let t = json!({
            "id": "soon", "idx": after + 1, "prompt": text, "attachments": files, "agent": run.agent, "model": run.model, "started_at": now_ms(),
        });
        let session = self.open_of(id).map_or(Value::Null, Transcript::session);
        self.soon_over(id);
        self.past.soon.push(Soon {
            n: self.past.n,
            task: id.to_owned(),
            after,
            ask: ask.map(str::to_owned),
            turn: read_turn(&session, &t),
        });
    }

    pub(crate) fn soon_over(&mut self, id: &str) {
        self.past.soon.retain(|x| x.task != id);
    }

    /// Its turn is here: gone for good, also when that turn is taken back later.
    pub(crate) fn soon_came(&mut self) {
        let mut all = std::mem::take(&mut self.past.soon);
        all.retain(|x| self.last_idx(&x.task) <= x.after);
        self.past.soon = all;
    }

    /// The wisp has it: it stays in sight until its turn is here, unless it waits in the queue or joined the one at work.
    /// Refused, it's gone.
    pub(crate) fn soon_answered(&mut self, n: u64, id: &str, r: &Result<Value, String>) {
        let turn = r.as_ref().is_ok_and(|v| !s(v, "turnId").is_empty());
        self.past.soon.retain(|x| x.n != n || x.task != id || r.is_ok() && (turn || x.ask.is_some()));
        if r.is_err() {
            self.trying.remove(id);
        }
    }

    /// Says one of the answers a task offers.
    pub fn answer(&mut self, id: &str, ask: Option<&str>, text: &str, tx: &mut Tx) {
        // pressed twice
        if self.just_said(id).is_some() {
            return;
        }
        self.past.made += 1;
        let n = self.past.made;
        if self.open_of(id).is_some() {
            self.past.n = n;
            self.say_soon(id, text, &[], ask);
            self.past.n = 0;
        } else if self.is_trying(id) {
            return;
        } else {
            self.tries(id);
        }
        if matches!(&self.page, Page::Task(p) if p == id) {
            self.latest(id, tx);
        }
        let why = For::Sent(n, id.to_owned(), String::new());
        match ask {
            Some(ask) => self.on(id).cmd("runtime.answer", json!({ "id": id, "text": text, "askId": ask }), why),
            None => self.on(id).cmd("runtime.followUp", json!({ "id": id, "text": text }), why),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test")]
    use rune::{Env, Runtime};
    use serde_json::{Value, json};
    use wisp_protocol::Row;

    use crate::link::{For, Link, News};
    use crate::state::{App, Page};

    fn row(e: &str, id: &str, v: Value) -> Row {
        Row { e: e.to_owned(), id: id.to_owned(), v }
    }

    fn task(state: &str) -> Row {
        let v = json!({ "id": "t", "agent": "claude", "state": state, "title": "Fix the login", "created_at": 1, "updated_at": 2, "body": { "cwd": "/w" } });
        row("session", "t", v)
    }

    fn turn(i: i64, prompt: &str, status: &str, blocks: &Value) -> Row {
        let v = json!({ "id": format!("turn{i}"), "session_id": "t", "idx": i, "prompt": prompt, "status": status, "by": "user", "started_at": 1000 + i, "body": { "answer": "It works.", "presentation": { "blocks": blocks } } });
        row("turn", &format!("turn{i}"), v)
    }

    /// A finished task whose answer suggests what to do next.
    fn done(link: Link, size: (f32, f32)) -> Runtime<App> {
        let mut rt = Runtime::new(App::with(link), crate::ui::view, size, Env::new(true, 2.0));
        let next = json!([{ "type": "next", "items": ["Write the tests"] }]);
        rt.update(move |s, _| {
            s.hear(vec![News::Snapshot("list".to_owned(), vec![task("review")])]);
            s.go(Page::Task("t".to_owned()));
            s.hear(vec![News::Snapshot("session:t".to_owned(), vec![task("review"), turn(0, "Fix it", "done", &next)])]);
        });
        frames(&mut rt, 30);
        rt
    }

    fn frames(rt: &mut Runtime<App>, n: usize) {
        for _ in 0..n {
            rt.frame(0.02);
        }
    }

    fn at(rt: &Runtime<App>, key: &str) -> Option<[f32; 4]> {
        rt.elements().iter().find(|e| !e.exiting && e.key.as_deref() == Some(key)).map(|e| e.rect)
    }

    fn says(rt: &Runtime<App>, words: &str) -> Option<[f32; 4]> {
        rt.elements().iter().find(|e| !e.exiting && e.text.as_deref() == Some(words)).map(|e| e.rect)
    }

    fn press(rt: &mut Runtime<App>, key: &str) {
        let r = at(rt, key).unwrap();
        let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
    }

    fn sent(asked: Vec<(String, Value, For)>) -> Vec<For> {
        asked.into_iter().filter(|x| x.0 == "runtime.followUp").map(|x| x.2).collect()
    }

    #[test]
    fn a_suggestion_is_your_message_a_frame_after_you_press_it() {
        for size in [(1100.0, 820.0), (400.0, 844.0)] {
            let (link, mut asked) = Link::caught();
            let mut rt = done(link, size);
            press(&mut rt, "n0");
            rt.frame(0.016);
            assert!(says(&rt, "Write the tests").is_some() && at(&rt, "now").is_some(), "{size:?}: it's there, and at work");
            assert!(at(&rt, "n0").is_none(), "{size:?}: nothing to press twice");
            rt.update(|s, _| assert_eq!(s.offered_words(), None, "nor to send again with Tab"));
            frames(&mut rt, 40);
            let was = says(&rt, "Write the tests").unwrap();
            let why = sent(asked());
            assert_eq!(why.len(), 1);
            rt.update(move |s, _| {
                s.hear(vec![News::Answer(why.into_iter().next().unwrap(), Ok(json!({ "turnId": "turn1" })))]);
            });
            frames(&mut rt, 2);
            assert!(says(&rt, "Write the tests").is_some(), "{size:?}: the answer came before its turn");
            rt.update(|s, _| {
                let op = |topic: &str, r: Row| {
                    serde_json::from_value(json!({ "topic": topic, "e": r.e, "id": r.id, "op": "upsert", "v": r.v })).unwrap()
                };
                let new = turn(1, "Write the tests", "running", &json!([]));
                s.hear(vec![News::Ops(vec![op("list", task("running")), op("session:t", task("running")), op("session:t", new)])]);
            });
            frames(&mut rt, 40);
            let all = rt.elements().iter().filter(|e| !e.exiting && e.text.as_deref() == Some("Write the tests")).count();
            assert_eq!(all, 1, "{size:?}: its turn took its place");
            let is = says(&rt, "Write the tests").unwrap();
            assert!((is[0] - was[0]).abs() < 1.0 && (is[1] - was[1]).abs() < 24.0, "{size:?}: and nothing jumped: {was:?} {is:?}");
        }
    }

    #[test]
    fn a_message_taken_back_does_not_come_again() {
        let mut rt = done(Link::offline(), (1100.0, 820.0));
        rt.update(|s, tx| s.answer("t", None, "Write the tests", tx));
        rt.update(|s, _| assert!(s.just_said("t").is_some()));
        let rows = |n: i64| (0..n).map(|i| turn(i, "Fix it", "done", &json!([]))).chain([task("review")]).collect::<Vec<_>>();
        rt.update(|s, _| {
            s.hear(vec![News::Snapshot("session:t".to_owned(), rows(2))]);
        });
        rt.update(|s, _| {
            s.hear(vec![News::Snapshot("session:t".to_owned(), rows(1))]);
        });
        rt.update(|s, _| assert!(s.just_said("t").is_none()));
    }

    #[test]
    fn an_answer_is_for_the_message_it_was() {
        let mut rt = done(Link::offline(), (1100.0, 820.0));
        rt.update(|s, tx| s.answer("t", None, "Write the tests", tx));
        rt.update(|s, _| {
            let n = s.past.made;
            s.hear(vec![News::Answer(For::Sent(n + 1, "t".to_owned(), String::new()), Err("No".to_owned()))]);
            assert!(s.just_said("t").is_some(), "another one was refused");
            s.hear(vec![News::Answer(For::Sent(n, "t".to_owned(), String::new()), Err("No".to_owned()))]);
            assert!(s.just_said("t").is_none());
        });
    }

    #[test]
    fn a_question_on_the_side_is_there_once_also_when_you_left() {
        let mut rt = done(Link::offline(), (1100.0, 820.0));
        rt.update(|s, _| {
            s.open.as_mut().unwrap().asked.push(json!({ "question": "Why?" }));
            s.go(Page::New);
            let e = json!({ "id": "b1", "question": "Why?", "pending": true });
            s.hear(vec![News::Answer(For::Aside("t".to_owned(), "Why?".to_owned()), Ok(e))]);
            s.go(Page::Task("t".to_owned()));
            let ids: Vec<_> = s.open.as_ref().unwrap().btw().iter().map(|x| x["id"].clone()).collect();
            assert_eq!(ids, ["b1"]);
        });
    }

    #[test]
    fn stopping_is_said_until_it_stops_and_not_of_its_next_run() {
        let (link, mut asked) = Link::caught();
        let mut a = App::with(link);
        let is = |a: &mut App, state: &str| {
            a.hear(vec![News::Snapshot("list".to_owned(), vec![task(state)])]);
            a.one_moment();
        };
        is(&mut a, "running");
        a.stop("t");
        a.stop("t");
        assert_eq!(asked().iter().filter(|x| x.0 == "runtime.stop").count(), 1);
        is(&mut a, "running");
        assert!(a.is_stopping("t"));
        is(&mut a, "review");
        is(&mut a, "running");
        assert!(!a.is_stopping("t"));
    }

    #[test]
    fn a_refused_one_is_a_suggestion_again() {
        let (link, mut asked) = Link::caught();
        let mut rt = done(link, (1100.0, 820.0));
        press(&mut rt, "n0");
        rt.frame(0.016);
        let why = sent(asked()).remove(0);
        rt.update(move |s, _| {
            s.hear(vec![News::Answer(why, Err("the task is gone".to_owned()))]);
        });
        frames(&mut rt, 4);
        assert!(at(&rt, "n0").is_some() && at(&rt, "now").is_none());
        rt.update(|s, _| assert_eq!(s.toasts.last().unwrap().text, "The task is gone"));
    }
}
