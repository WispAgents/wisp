//! The other computers' wisps, each followed through this one (`/api/peer/<id>`), so their tasks stand in the same list
//! and are opened, answered and shipped the same way.

use serde_json::{Value, json};
use wisp_protocol::{Change, EntityOp, Row};
use wisp_view::model::{Tasks, s};
use wisp_view::sections::Projects;

use crate::compose::Place;
use crate::link::{For, Link, News, Then};
use crate::state::App;

/// The key a row from another computer carries: that computer's id here.
pub(crate) const FROM: &str = "fromComputer";

pub struct Far {
    pub link: Link,
    pub tasks: Tasks,
}

impl App {
    /// The computer this task lives on, None for this one.
    pub fn machine_of(&self, task: &str) -> Option<&str> {
        let task = crate::beside::about(task).unwrap_or(task);
        self.task(task).map(|t| s(t, FROM)).filter(|m| !m.is_empty())
    }

    /// The link this task's commands go through.
    pub fn on(&self, task: &str) -> &Link {
        self.machine_of(task).and_then(|m| self.far.get(m)).map_or(&self.link, |f| &f.link)
    }

    pub fn place_name(&self, id: &str) -> String {
        self.machines.iter().find(|m| s(m, "id") == id).map_or_else(
            || "another computer".to_owned(),
            |m| if crate::boxes::is_box(m) { "Sandbox".to_owned() } else { s(m, "name").to_owned() },
        )
    }

    /// Where a task runs, as it's said.
    pub fn where_is(&self, task: &str) -> String {
        self.machine_of(task).map_or_else(|| self.home_name(), |m| self.place_name(m))
    }

    /// The projects of the computer the next prompt runs on.
    pub fn projects(&self) -> &Projects {
        match &self.place {
            Place::Far(id) => self.far.get(id).map_or(&self.tasks.projects, |f| &f.tasks.projects),
            _ => &self.tasks.projects,
        }
    }

    /// The computers as this wisp lists them. Each is followed, and none is woken for it: one that sleeps shows the
    /// tasks it had when it was last heard.
    pub fn machines_came(&mut self, v: &Value) {
        let before = std::mem::replace(&mut self.machines, v.as_array().cloned().unwrap_or_default());
        let was = |id: &str| before.iter().find(|m| s(m, "id") == id).map_or("", |m| s(m, "state"));
        let now: Vec<(String, String)> = self.machines.iter().map(|m| (s(m, "id").to_owned(), s(m, "state").to_owned())).collect();
        let gone: Vec<String> = self.far.keys().filter(|k| !now.iter().any(|m| m.0 == **k)).cloned().collect();
        for id in gone {
            self.far.remove(&id);
            self.tasks.rows.retain(|_, t| s(t, FROM) != id);
        }
        for (id, state) in now {
            // it woke: a new link hears it at once, where the old one waits out its next try
            let woke = state == "online" && was(&id) != "online" && !was(&id).is_empty();
            if self.far.contains_key(&id) && !woke {
                continue;
            }
            let link = Link::open_quiet(&format!("{}/api/peer/{id}", self.here.url), &["list", "config"]);
            if let Some(w) = &self.waker {
                link.waker(w);
            }
            let open = self.open.as_ref().map(|o| o.task.clone()).filter(|t| self.machine_of(t) == Some(id.as_str()));
            if let Some(t) = open {
                link.watch(format!("session:{t}"), true);
            }
            let tasks = self.far.remove(&id).map_or_else(Tasks::default, |f| f.tasks);
            self.far.insert(id.clone(), Far { link, tasks });
            if state != "online" {
                self.remember(&id);
            }
        }
        self.arrange();
    }

    /// The tasks a computer had when it was last heard, until it answers itself.
    fn remember(&mut self, id: &str) {
        let me = id.to_owned();
        let came = Then::new(move |a: &mut Self, r: Result<Value, String>| {
            let Ok(v) = r else { return };
            let Some(f) = a.far.get_mut(&me).filter(|f| f.tasks.rows.is_empty()) else { return };
            let rows: Vec<Row> = v
                .as_array()
                .into_iter()
                .flatten()
                .map(|r| Row { e: "session".to_owned(), id: s(r, "id").to_owned(), v: r.get("v").cloned().unwrap_or_default() })
                .collect();
            f.tasks.fold(Some(rows), Vec::new());
            a.join_far(&me);
        });
        self.link.cmd("machines.sessions", json!({ "id": id }), For::Then(came));
    }

    /// The computer this task is on sleeps, or can't be reached: its name, and whether it's only asleep.
    #[must_use]
    pub fn away(&self, task: &str) -> Option<(String, bool)> {
        let id = self.machine_of(task)?;
        let m = self.machines.iter().find(|m| s(m, "id") == id)?;
        (s(m, "state") != "online").then(|| (s(m, "name").to_owned(), matches!(s(m, "state"), "asleep" | "waking" | "connecting")))
    }

    /// Opening one of its tasks wakes the computer.
    pub fn wake_for(&mut self, task: &str) {
        let Some(id) = self.away(task).and_then(|_| self.machine_of(task)).map(str::to_owned) else { return };
        self.link.cmd("machines.connect", json!({ "id": id }), For::Awake(id.clone()));
    }

    /// A picked computer that sleeps is woken.
    pub fn wake_place(&mut self, p: &Place) {
        if let Place::Far(id) = p
            && self.machines.iter().any(|m| s(m, "id") == id && s(m, "state") != "online")
        {
            self.link.cmd("machines.connect", json!({ "id": id }), For::Awake(id.clone()));
            self.say(format!("Waking {}", self.place_name(id)));
        }
    }

    /// Picks where the next task runs, waking that computer if it sleeps.
    pub fn pick_place(&mut self, p: Place) {
        self.pop = None;
        self.wake_place(&p);
        self.place = p;
        // the project you had stays, set up there on send if that computer hasn't it
        let has = self.projects().list.iter().any(|p| p.id == self.pick.project);
        if has || self.pick.project.is_empty() || self.to_set_up().is_some() {
            return;
        }
        self.pick.project = self.projects().list.first().map_or_else(String::new, |p| p.id.clone());
    }

    /// What came from the other computers. Their lists are folded into the one list; the open task's own news and the
    /// answers to commands are heard as this computer's are.
    pub fn poll_far(&mut self) -> bool {
        let mut drew = false;
        let ids: Vec<String> = self.far.keys().cloned().collect();
        for id in ids {
            let Some(news) = self.far.get(&id).map(|f| f.link.take()) else { continue };
            if news.is_empty() {
                continue;
            }
            drew = true;
            let mut rest = Vec::new();
            for n in news {
                match n {
                    News::Snapshot(topic, rows) if topic == "list" => {
                        if let Some(f) = self.far.get_mut(&id) {
                            f.tasks.fold(Some(rows), Vec::new());
                        }
                        self.join_far(&id);
                    }
                    News::Snapshot(topic, rows) if topic == "config" => {
                        if let Some(f) = self.far.get_mut(&id) {
                            f.tasks.projects.fold_on(None, Some(rows), Vec::new());
                        }
                    }
                    News::Ops(ops) => {
                        let (list, mine): (Vec<EntityOp>, Vec<EntityOp>) =
                            ops.into_iter().partition(|o| matches!(o.topic.as_str(), "list" | "config"));
                        self.open_hears(&list);
                        self.far_ops(&id, list);
                        rest.push(News::Ops(mine));
                    }
                    // another computer's name is its row's, never this one's
                    News::State(_) | News::Named(_) => {}
                    n => rest.push(n),
                }
            }
            self.hear(rest);
        }
        drew
    }

    fn far_ops(&mut self, from: &str, ops: Vec<EntityOp>) {
        if ops.is_empty() {
            return;
        }
        let lost = self.unplaced();
        let Some(f) = self.far.get_mut(from) else { return };
        let (list, config): (Vec<EntityOp>, Vec<EntityOp>) = ops.into_iter().partition(|o| o.topic.as_str() == "list");
        f.tasks.projects.fold_on(None, None, config);
        let gone: Vec<String> = list.iter().filter(|o| matches!(o.change, Change::Del)).map(|o| o.id.clone()).collect();
        let ids: Vec<String> = list.iter().map(|o| o.id.clone()).collect();
        f.tasks.fold(None, list);
        for id in gone {
            self.tasks.rows.remove(&id);
        }
        let rows: Vec<(String, Value)> = ids.into_iter().filter_map(|id| Some((id.clone(), f.tasks.rows.get(&id)?.clone()))).collect();
        for (id, row) in rows {
            self.take_in(from, id, row);
        }
        self.arrange();
        self.placed(lost);
    }

    fn take_in(&mut self, from: &str, id: String, mut row: Value) {
        if let Some(o) = row.as_object_mut() {
            o.insert(FROM.to_owned(), json!(from));
        }
        self.tasks.rows.insert(id, row);
    }

    /// Every task of that computer again: after its list came whole, or this computer's did and dropped them.
    fn join_far(&mut self, from: &str) {
        let lost = self.unplaced();
        self.tasks.rows.retain(|_, t| s(t, FROM) != from);
        let Some(f) = self.far.get(from) else { return };
        let rows: Vec<(String, Value)> = f.tasks.rows.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        for (id, row) in rows {
            self.take_in(from, id, row);
        }
        self.arrange();
        self.placed(lost);
    }

    /// The open task, while no list has it: opened by its address before its computer said what it has.
    fn unplaced(&self) -> Option<String> {
        self.open.as_ref().map(|o| o.task.clone()).filter(|t| self.task(t).is_none())
    }

    /// It turned out to be on another computer: that one is asked for it, and is woken if it sleeps.
    fn placed(&mut self, lost: Option<String>) {
        let Some(id) = lost.filter(|t| self.machine_of(t).is_some()) else { return };
        self.link.watch(format!("session:{id}"), false);
        self.wake_for(&id);
        self.on(&id).watch(format!("session:{id}"), true);
        self.look_watch();
    }

    pub fn join_all(&mut self) {
        let ids: Vec<String> = self.far.keys().cloned().collect();
        for id in ids {
            self.join_far(&id);
        }
    }
}
