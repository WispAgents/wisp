//! A side discussion open beside the task it's about (ADR-0224): the panel's own tab, with that task's turns and a
//! reply box. What there can be one of (the keys, the prompt box and what it adds) stays with the main task.

use rune::TextEdit;
use serde_json::{Value, json};
use wisp_protocol::{Change, EntityOp};
use wisp_view::model::{Transcript, s};
use wisp_view::sections::Section;

use crate::link::{For, Then};
use crate::panel::Tab;
use crate::state::{App, Dirty, Page, Turn};

/// A task being read: its transcript, its turns as they're drawn, and which of them something came for.
#[derive(Debug)]
pub struct Seat {
    pub t: Transcript,
    pub turns: Vec<Turn>,
    pub dirty: Dirty,
    /// it was settled when you opened it: it stays until you close it
    pub settled: bool,
}

/// Where the words of a discussion not started yet are kept.
#[must_use]
pub fn draft_of(task: &str) -> String {
    format!("side:{task}")
}

/// The task a discussion not started yet is about, from where its words are kept.
#[must_use]
pub fn about(key: &str) -> Option<&str> {
    key.strip_prefix("side:")
}

fn settled(t: &Value) -> bool {
    matches!(Section::of(t), Section::Done | Section::Archived)
}

/// Takes in a task's news, noting which turns to read again.
pub fn take_in(o: &mut Transcript, dirty: &mut Dirty, news: &[EntityOp]) {
    let topic = format!("session:{}", o.task);
    // a change to the task's own row, which the list has too, comes once: on the list
    let own = |x: &EntityOp| x.topic.as_str() == "list" && x.e == "session" && x.id == o.task && matches!(x.change, Change::Patch { .. });
    let mine: Vec<EntityOp> = news.iter().filter(|x| x.topic.as_str() == topic || own(x)).cloned().collect();
    if mine.is_empty() {
        return;
    }
    for op in &mine {
        match (op.e.as_str(), &op.change) {
            ("turn", Change::Del) => *dirty = Dirty::All,
            ("turn", _) => dirty.turn(op.id.clone()),
            ("event", Change::Upsert { v }) => dirty.turn(s(v, "turn_id").to_owned()),
            ("event", Change::Append { v }) => v.iter().for_each(|x| dirty.turn(s(x, "turn_id").to_owned())),
            ("event", _) => *dirty = Dirty::All,
            // the session's own row: its title, its queue. No turn is drawn from it
            _ => {}
        }
    }
    o.ops(mine);
}

/// It asks you something, or answered and you haven't read it.
#[must_use]
pub fn news(t: &Value) -> bool {
    t.get("unread").and_then(Value::as_bool) == Some(true) || matches!(s(t, "state"), "waiting" | "asking")
}

impl App {
    /// The transcript of a task on screen: the page's, or the one beside it.
    pub fn open_of(&self, id: &str) -> Option<&Transcript> {
        let beside = || self.beside.as_ref().map(|b| &b.t).filter(|t| t.task == id);
        let more = || self.talks.get(id).or_else(|| self.tiles.seats.get(id)).map(|b| &b.t);
        self.open.as_ref().filter(|o| o.task == id).or_else(beside).or_else(more)
    }

    pub fn turns_of(&self, id: &str) -> &[Turn] {
        match &self.beside {
            Some(b) if b.t.task == id => &b.turns,
            _ => self.talks.get(id).or_else(|| self.tiles.seats.get(id)).map_or(&self.turns, |b| &b.turns),
        }
    }

    /// The task's side discussions, the last one first. Settled ones are put away, unless the task is too.
    #[must_use]
    pub fn sides_of(&self, id: &str) -> Vec<(&String, &Value)> {
        let all = self.sides.get(id).into_iter().flatten().filter_map(|k| Some((k, self.task(k)?)));
        let over = self.task(id).is_some_and(settled);
        // a call is in the conversation itself
        let all = all.filter(|(_, t)| !wisp_view::model::is_call(t));
        let mine = |k: &str| self.beside.as_ref().is_some_and(|b| b.t.task == k);
        all.filter(|(k, t)| mine(k) || !(settled(t) && !over || Section::of(t) == Section::Archived)).collect()
    }

    /// One of them asks you something, or answered and you haven't read it.
    #[must_use]
    pub fn side_news(&self, id: &str) -> bool {
        self.sides_of(id).iter().any(|(_, t)| news(t))
    }

    /// The Side tab: the discussion you had open, else the last one, else one to start.
    pub fn open_sides(&mut self) {
        let Page::Task(id) = self.page.clone() else { return };
        if self.beside.is_some() && !self.panel.fresh {
            return self.show(Some(Tab::Side));
        }
        // which ones there are comes with the list
        if !self.loaded {
            return self.show(Some(Tab::Side));
        }
        let was = self.layout_mut().and_then(|x| x.side.take());
        // one that has a place among the tasks isn't the panel's too
        let mut all = self.sides_of(&id).into_iter().map(|x| x.0).filter(|k| !self.tiled() || !self.tile(k));
        let last = all.clone().next();
        match all.find(|k| was.as_ref() == Some(*k)).or(last).filter(|_| was.as_deref() != Some("")).cloned() {
            Some(k) => self.open_beside(&k),
            None => self.fresh_side(),
        }
    }

    fn fresh_side(&mut self) {
        let Page::Task(id) = &self.page else { return };
        self.drafts.entry(draft_of(id)).or_insert_with(|| TextEdit::new(""));
        self.panel.fresh = true;
        self.show(Some(Tab::Side));
    }

    /// A new discussion to write, with the keys in its box.
    pub fn new_side(&mut self, tx: &mut rune::Tx) {
        self.fresh_side();
        tx.focus_when_shown("side-new", false);
    }

    /// Whose words the Side tab's box has: the open discussion's, or the new one's.
    #[must_use]
    pub fn side_box(&self) -> Option<String> {
        match &self.beside {
            Some(b) if !self.panel.fresh => Some(b.t.task.clone()),
            _ => self.page_task().map(draft_of),
        }
    }

    /// The key of the field you type in, in the box that `key` names.
    #[must_use]
    pub fn field_of(&self, key: &str) -> &'static str {
        match key {
            _ if about(key).is_some() => "side-new",
            _ if key != self.draft_key() && self.side_box().as_deref() == Some(key) => "side-prompt",
            _ => "prompt",
        }
    }

    /// The mode a box is set to: a new discussion has its task's until you pick one, and never less than Edits.
    #[must_use]
    pub fn mode_of(&self, id: &str) -> String {
        let Some(lead) = about(id) else { return self.task(id).map_or_else(String::new, |t| s(t, "mode").to_owned()) };
        let picked = self.runs.get(id).map(|r| r.mode.clone()).filter(|m| !m.is_empty());
        picked.unwrap_or_else(|| if self.task(lead).is_some_and(|t| s(t, "mode") == "auto") { "auto" } else { "edits" }.to_owned())
    }

    /// Starts one with these words. They're on screen at once; the discussion takes their place when it's there.
    pub fn ask_side(&mut self, words: &str) {
        self.start_side(words, Vec::new());
    }

    fn start_side(&mut self, words: &str, files: Vec<crate::compose::File>) {
        let Page::Task(lead) = self.page.clone() else { return };
        self.fresh_side();
        self.panel.asked = Some(words.to_owned());
        let key = draft_of(&lead);
        self.past.made += 1;
        let n = self.past.made;
        self.past.sends(crate::launch::Sent {
            n,
            page: self.page.clone(),
            key: key.clone(),
            text: words.to_owned(),
            files: files.clone(),
            links: Vec::new(),
            extra: crate::compose::Extra::default(),
            comments: Vec::new(),
            to: self.moves.get(&key).cloned(),
            pins: Vec::new(),
        });
        let mut args = json!({ "prompt": words, "parentId": lead });
        // only what you picked: the rest is the task's own
        if let Some(r) = self.runs.get(&key) {
            for (k, v) in [("agent", &r.agent), ("model", &r.model), ("effort", &r.effort), ("mode", &r.mode)] {
                if !v.is_empty() {
                    args[k] = json!(v);
                }
            }
        }
        let files: Vec<Value> = files.into_iter().filter_map(|f| f.sent).collect();
        if self.crosses(&key) {
            return self.cross_side(&lead, args, files, n);
        }
        if !files.is_empty() {
            args["attachments"] = json!(files);
        }
        let made = Self::side_made(&lead, n, None);
        self.on(&lead).cmd("runtime.create", args, made);
    }

    /// The new discussion is there, or its words go back in the box. `row`: how it stands until the computer it's on
    /// says so itself, when that isn't the task's.
    pub(crate) fn side_made(lead: &str, n: u64, row: Option<Value>) -> For {
        let of = lead.to_owned();
        For::Then(Then::new(move |me: &mut Self, r: Result<Value, String>| {
            let v = match r {
                Ok(v) => v,
                Err(e) => return me.sent_back(n, e),
            };
            me.past.took(n);
            let id = v.pointer("/session/id").and_then(Value::as_str).unwrap_or_else(|| s(&v, "id")).to_owned();
            if let Some(mut row) = row.filter(|_| me.task(&id).is_none()) {
                row["id"] = json!(id);
                me.tasks.rows.insert(id.clone(), row);
                me.arrange();
            }
            // you went to another task meanwhile: it's in this one's list
            if me.page == Page::Task(of) {
                me.panel.asked = None;
                if me.in_sight(Tab::Side) && me.panel.fresh {
                    me.open_beside(&id);
                }
            }
        }))
    }

    /// What's in the new discussion's box is asked.
    pub fn send_side(&mut self) {
        let key = draft_of(self.draft_key());
        if self.panel.asked.is_some() {
            return;
        }
        let Some((words, files)) = self.take_box(&key) else { return };
        self.start_side(&words, files);
    }

    /// The words and files of the box that `key` names, out of it. None: there's nothing in it, or a file isn't there yet.
    fn take_box(&mut self, key: &str) -> Option<(String, Vec<crate::compose::File>)> {
        let words = self.drafts.get(key).map_or_else(String::new, |d| d.text.trim().to_owned());
        let files = self.files.get(key).cloned().unwrap_or_default();
        if words.is_empty() && files.is_empty() {
            return None;
        }
        if files.iter().any(|f| f.sent.is_none()) {
            self.say("Still attaching your files".to_owned());
            return None;
        }
        if self.voice.as_ref().is_some_and(|v| v.key == key) {
            self.voice = None;
        }
        self.drafts.insert(key.to_owned(), TextEdit::new(""));
        self.files.remove(key);
        Some((words, files))
    }

    /// Files picked for the Side tab's box.
    pub fn attach_beside(&mut self, l: Vec<rune::FileHandle>) {
        let Some(key) = self.side_box() else { return };
        for f in l {
            self.attach_in(&key, f.name().to_owned(), crate::link::Bytes::Picked(f));
        }
    }

    /// Opens a task beside the one on screen. With no task there it opens as the page.
    pub fn open_beside(&mut self, id: &str) {
        let Page::Task(main) = &self.page else { return self.go(Page::Task(id.to_owned())) };
        if main == id {
            return self.show(None);
        }
        if self.tiled() && self.tile(id) {
            return self.go(Page::Task(id.to_owned()));
        }
        self.panel.fresh = false;
        if self.beside.as_ref().is_none_or(|b| b.t.task != id) {
            self.leave_beside();
            self.on(id).watch(format!("session:{id}"), true);
            let (t, turns) = self.from_kept(id);
            self.drafts.entry(id.to_owned()).or_insert_with(|| TextEdit::new(""));
            self.beside = Some(Seat { t, turns, dirty: Dirty::No, settled: self.task(id).is_some_and(settled) });
        }
        if self.task(id).is_some_and(|t| t.get("unread").and_then(Value::as_bool) == Some(true)) {
            self.on(id).cmd("runtime.markRead", json!({ "id": id, "unread": false }), crate::link::For::Other);
        }
        self.show(Some(Tab::Side));
    }

    /// The calls about the task on screen that are read in its conversation: the latest, and those you opened.
    pub fn look_calls(&mut self) {
        const LATEST: usize = 5;
        let of = self.page_task().and_then(|id| self.sides.get(id)).into_iter().flatten();
        let all = of.filter(|k| self.task(k).is_some_and(|t| wisp_view::model::is_call(t) && !s(t, "parentId").is_empty()));
        let want: Vec<String> = all.enumerate().filter(|(i, k)| *i < LATEST || self.heard.contains(*k)).map(|x| x.1.clone()).collect();
        for k in want {
            if self.talks.contains_key(&k) || self.tiles.seats.contains_key(&k) {
                continue;
            }
            self.on(&k).watch(format!("session:{k}"), true);
            let (t, turns) = self.from_kept(&k);
            self.talks.insert(k, Seat { t, turns, dirty: Dirty::No, settled: true });
        }
    }

    /// Reads a call that's a line in the conversation: there, or on its own page when it's a task of its own.
    pub fn read_call(&mut self, id: &str) {
        if self.task(id).is_some_and(|t| s(t, "parentId").is_empty()) {
            return self.go(Page::Task(id.to_owned()));
        }
        self.heard.insert(id.to_owned());
        self.look_calls();
    }

    pub fn leave_talks(&mut self) {
        for b in std::mem::take(&mut self.talks).into_values() {
            self.put_by(b.t, b.turns);
        }
        self.heard.clear();
    }

    /// Lets the task beside go; it stays whole in memory a while, as any task you leave.
    pub fn leave_beside(&mut self) {
        if let Some(b) = self.beside.take() {
            self.put_by(b.t, b.turns);
        }
        if self.panel.tab == Some(Tab::Side) {
            self.panel.tab = None;
        }
    }

    /// A discussion that was settled or deleted closes by itself; the tab goes on to the next one.
    pub fn check_beside(&mut self) {
        // the list came after the task was opened
        if self.loaded && self.beside.is_none() && !self.panel.fresh && self.in_sight(Tab::Side) {
            self.take_layout();
        }
        let over = self.beside.as_ref().is_some_and(|b| self.task(&b.t.task).map_or(!b.turns.is_empty(), |t| settled(t) && !b.settled));
        if !over {
            return;
        }
        let shown = self.in_sight(Tab::Side) && !self.panel.fresh;
        self.leave_beside();
        let next = self.page_task().and_then(|id| self.sides_of(id).first().map(|x| x.0.clone()));
        if let Some(k) = next.filter(|_| shown) {
            self.open_beside(&k);
        }
    }

    pub(crate) fn page_task(&self) -> Option<&str> {
        match &self.page {
            Page::Task(id) => Some(id),
            _ => None,
        }
    }

    /// The side box's words go to the task beside, without what the main box adds.
    pub fn send_beside(&mut self) {
        let Some(id) = self.beside.as_ref().map(|b| b.t.task.clone()) else { return };
        let Some((text, files)) = self.take_box(&id) else { return };
        let files: Vec<Value> = files.into_iter().filter_map(|f| f.sent).collect();
        let extra = std::mem::take(&mut self.extra);
        self.past.n = 0;
        self.send_on(&id, &text, None, &files);
        self.extra = extra;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_task_asks_next_replaces_what_it_asked() {
        let of = |topic: &str, change: Value| -> EntityOp {
            let mut o = json!({ "topic": topic, "e": "session", "id": "t" });
            o.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());
            serde_json::from_value(o).unwrap()
        };
        let mut o = Transcript::new("t");
        let mut dirty = Dirty::No;
        let row = json!({ "id": "t", "body": { "ext": { "wisp.runtime": { "ask": { "id": "1", "question": "First?" } } } } });
        take_in(&mut o, &mut dirty, &[of("session:t", json!({ "op": "upsert", "v": row }))]);
        assert_eq!(o.ask().unwrap().question, "First?");
        // the wisp sends a change to a row two topics have once, on the list
        let next = json!([{ "op": "replace", "path": "/body/ext/wisp.runtime/ask", "value": { "id": "2", "question": "Second?" } }]);
        take_in(&mut o, &mut dirty, &[of("list", json!({ "op": "patch", "ops": next }))]);
        assert_eq!(o.ask().unwrap().question, "Second?");
        // another task's isn't this one's
        let mut other = of("list", json!({ "op": "patch", "ops": [{ "op": "remove", "path": "/body/ext/wisp.runtime/ask" }] }));
        other.id = "u".to_owned();
        take_in(&mut o, &mut dirty, &[other]);
        assert!(o.ask().is_some());
    }
}

#[cfg(test)]
mod tabs {
    use rune::{Env, Runtime};
    use wisp_protocol::Row;

    use super::*;
    use crate::link::{Link, News};

    fn task(id: &str, state: &str, more: &Value) -> Row {
        let mut v = json!({ "id": id, "state": state, "title": id, "cwd": "/code/web", "created_at": 1, "updated_at": 2 });
        v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        Row { e: "session".to_owned(), id: id.to_owned(), v }
    }

    /// A task with one helper and two side discussions, the second one newer.
    fn open(wide: f32, side: &str) -> Runtime<App> {
        let of = json!({ "id": "t", "title": "t" });
        let mut rt = Runtime::new(App::with(Link::offline()), crate::ui::view, (wide, 800.0), Env::default());
        rt.frame(0.02);
        rt.update(|s, _| {
            s.hear(vec![News::Snapshot(
                "list".to_owned(),
                vec![
                    task("t", "running", &json!({})),
                    task("help", "running", &json!({ "parentId": "t" })),
                    task("why", "review", &json!({ "parentId": "t", "sideOf": of })),
                    task("canvas", side, &json!({ "parentId": "t", "sideOf": of, "created_at": 5 })),
                ],
            )]);
            s.go(Page::Task("t".to_owned()));
        });
        rt.frame(0.02);
        rt
    }

    /// A phone has no panel button: its More says a side has news, and leads to them.
    #[test]
    fn a_phone_hears_of_them_too() {
        assert!(!sees(&mut open(390.0, "review"), "news"));
        let mut rt = open(390.0, "asking");
        assert!(sees(&mut rt, "news"));
        rt.update(|s, tx| s.task_do("t", "sides", tx));
        assert!(sees(&mut rt, "side-pick") && rt.state.panel.tab == Some(Tab::Side));
    }

    fn sees(rt: &mut Runtime<App>, key: &str) -> bool {
        for _ in 0..30 {
            rt.frame(0.02);
        }
        rt.elements().iter().any(|e| e.key.as_deref() == Some(key) && !e.exiting)
    }

    #[test]
    fn a_side_discussion_is_nobodys_helper() {
        let mut rt = open(1300.0, "running");
        assert_eq!((rt.state.kids["t"].len(), rt.state.sides["t"].clone()), (1, vec!["canvas".to_owned(), "why".to_owned()]));
        // Activity has a part for each
        rt.update(|s, _| s.toggle_activity());
        assert!(sees(&mut rt, "act-Helpers") && sees(&mut rt, "act-Side discussions"));
        // stopping the task stops its helper only, and says so
        rt.state.tasks.rows.get_mut("help").unwrap()["state"] = json!("review");
        rt.update(|s, _| s.ask_stop("t"));
        assert!(rt.state.ask.is_none(), "nothing else stops, so nothing is asked");
    }

    #[test]
    fn the_side_tab_picks_one_of_them_and_starts_another() {
        for wide in [1300.0, 390.0] {
            let mut rt = open(wide, "review");
            rt.update(|s, _| s.open_sides());
            assert_eq!(rt.state.beside.as_ref().map(|b| b.t.task.as_str()), Some("canvas"), "the last one");
            assert!(matches!(&rt.state.page, Page::Task(t) if t == "t"), "the task stays where it was, on a phone too");
            assert!(sees(&mut rt, "side-pick") && sees(&mut rt, "side-more"), "one line says which, and has the others");
            rt.update(App::new_side);
            assert!(sees(&mut rt, "side-new"), "{wide}: a box for a new one");
            rt.update(|s, _| {
                s.drafts.insert(draft_of("t"), TextEdit::new("Would a canvas do?"));
                s.send_side();
            });
            assert_eq!(rt.state.panel.asked.as_deref(), Some("Would a canvas do?"));
            assert!(!sees(&mut rt, "side-new"), "your words stand there until it's made");
            rt.update(|s, _| s.open_beside("why"));
            assert!(!rt.state.panel.fresh && sees(&mut rt, "side-prompt"));
        }
    }

    #[test]
    fn a_settled_one_leaves_the_list_and_the_next_takes_its_place() {
        let mut rt = open(1300.0, "review");
        rt.update(|s, _| s.open_sides());
        rt.update(|s, _| {
            s.tasks.rows.get_mut("canvas").unwrap()["state"] = json!("done");
            s.check_beside();
        });
        assert_eq!(rt.state.beside.as_ref().map(|b| b.t.task.as_str()), Some("why"));
        assert_eq!((rt.state.panel.tab, rt.state.sides_of("t").len()), (Some(Tab::Side), 1));
    }

    #[test]
    fn one_that_asks_is_said_while_the_panel_is_closed() {
        let mut rt = open(1300.0, "waiting");
        assert!(rt.state.side_news("t") && sees(&mut rt, "helper-canvas"));
        rt.update(|s, _| s.open_sides());
        assert!(!sees(&mut rt, "helper-canvas"), "its own tab says it");
    }

    /// What `runtime.create` was asked with, and what waits for it.
    fn made(all: &mut impl FnMut() -> Vec<(String, Value, For)>) -> Option<(Value, For)> {
        all().into_iter().find(|x| x.0 == "runtime.create").map(|x| (x.1, x.2))
    }

    #[test]
    fn a_new_one_runs_on_what_you_picked_for_it_and_else_as_its_task_does() {
        let mut rt = open(1300.0, "review");
        let (link, mut all) = Link::caught();
        rt.update(|s, tx| {
            s.link = link;
            let t = s.tasks.rows.get_mut("t").unwrap();
            (t["agent"], t["model"], t["mode"]) = (json!("claude"), json!("opus"), json!("plan"));
            s.new_side(tx);
            s.ask_side("Why?");
        });
        assert_eq!(made(&mut all).unwrap().0, json!({ "prompt": "Why?", "parentId": "t" }));
        let key = draft_of("t");
        rt.update(|s, _| {
            s.panel.asked = None;
            assert_eq!((s.run_of(&key).model.as_str(), s.mode_of(&key).as_str()), ("opus", "edits"), "as the task, never below Edits");
            s.set_mode(Some(&key), "plan");
            s.run_on(Some(&key), "codex", "gpt", "");
            assert_eq!(s.run_of("t").agent, "claude", "the task keeps its own");
            s.files.insert(key.clone(), vec![crate::compose::File { n: 1, name: "a.png".into(), sent: Some(json!({ "id": "f" })) }]);
            s.drafts.insert(key.clone(), TextEdit::new("And now?"));
            s.send_side();
            assert!(!s.files.contains_key(&key));
        });
        let (asked, why) = made(&mut all).unwrap();
        let want = json!({ "prompt": "And now?", "parentId": "t", "agent": "codex", "model": "gpt", "mode": "plan", "attachments": [{ "id": "f" }] });
        assert_eq!(asked, want);
        // refused: the words and the files are back in its box
        rt.update(|s, _| {
            s.hear(vec![News::Answer(why, Err("No".to_owned()))]);
        });
        assert_eq!((rt.state.drafts[&key].text.as_str(), rt.state.files[&key].len()), ("And now?", 1));
        assert!(rt.state.panel.asked.is_none() && sees(&mut rt, "side-new"));
    }

    #[test]
    fn the_box_of_a_new_one_picks_the_agent_the_mode_and_the_computer() {
        for wide in [1300.0, 390.0] {
            let mut rt = open(wide, "review");
            rt.update(App::new_side);
            for key in ["side-plus", "side-agent", "side-mode", "side-place", "side-send"] {
                assert!(sees(&mut rt, key), "{wide}: {key}");
            }
            for pop in [crate::state::Pop::Agent, crate::state::Pop::Mode, crate::state::Pop::Place, crate::state::Pop::Plus] {
                rt.update(|s, tx| s.open_for(crate::goes::Goes::Side, pop, tx));
                assert!(sees(&mut rt, "pop"), "{wide}: {pop:?}");
            }
            assert!(sees(&mut rt, "add-files"));
        }
    }

    #[test]
    fn one_on_another_computer_starts_there_and_stands_beside_its_task() {
        let mut rt = open(1300.0, "review");
        let ((here, mut asked_here), (there, mut asked_there)) = (Link::caught(), Link::caught());
        let key = draft_of("t");
        rt.update(|s, tx| {
            s.link = here;
            s.machines = vec![json!({ "id": "m", "name": "studio", "state": "online" })];
            s.far.insert("m".to_owned(), crate::far::Far { link: there, tasks: wisp_view::model::Tasks::default() });
            s.new_side(tx);
            s.move_to(&key, crate::compose::Place::Far("m".to_owned()));
            s.drafts.insert(key.clone(), TextEdit::new("Does it build there?"));
            s.send_side();
        });
        let origin = asked_here().into_iter().find(|x| x.0 == "git.origin").unwrap().2;
        rt.update(|s, _| {
            s.hear(vec![News::Answer(origin, Ok(json!({ "origin": "git@x:web.git", "root": "/code/web" })))]);
        });
        let checkout = asked_there().into_iter().find(|x| x.0 == "git.checkout").unwrap().2;
        rt.update(|s, _| {
            s.hear(vec![News::Answer(checkout, Ok(json!({ "dir": "/srv/web" })))]);
        });
        let (a, why) = made(&mut asked_there).unwrap();
        assert_eq!((s(&a, "prompt"), s(&a, "parentId"), s(&a, "cwd")), ("Does it build there?", "t", "/srv/web"));
        assert_eq!(a.pointer("/ext/wisp.runtime/sideOf/id"), Some(&json!("t")));
        assert!(asked_here().iter().all(|x| x.0 != "runtime.stop"), "the task goes on");
        rt.update(|s, _| {
            s.hear(vec![News::Answer(why, Ok(json!({ "id": "far" })))]);
        });
        assert_eq!(rt.state.beside.as_ref().map(|b| b.t.task.as_str()), Some("far"));
        assert_eq!((rt.state.machine_of("far"), rt.state.sides["t"].len()), (Some("m"), 3));
        assert!(sees(&mut rt, "side-prompt") && sees(&mut rt, "side-where"), "and says where it is");
    }
}
