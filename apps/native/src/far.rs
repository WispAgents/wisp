//! The other computers' wisps, each followed through this one (`/api/peer/<id>`), so their tasks stand in the same list
//! and are opened, answered and shipped the same way.

use serde_json::{Value, json};
use wisp_protocol::{Change, EntityOp};
use wisp_view::model::{Tasks, s};
use wisp_view::sections::Projects;

use crate::compose::Place;
use crate::link::{For, Link, News};
use crate::state::App;

/// The key a row from another computer carries: that computer's id here.
const FROM: &str = "fromComputer";

pub struct Far {
    pub link: Link,
    pub tasks: Tasks,
}

impl App {
    /// The computer this task lives on, None for this one.
    pub fn machine_of(&self, task: &str) -> Option<&str> {
        self.task(task).map(|t| s(t, FROM)).filter(|m| !m.is_empty())
    }

    /// The link this task's commands go through.
    pub fn on(&self, task: &str) -> &Link {
        self.machine_of(task).and_then(|m| self.far.get(m)).map_or(&self.link, |f| &f.link)
    }

    pub fn place_name(&self, id: &str) -> String {
        self.machines.iter().find(|m| s(m, "id") == id).map_or_else(|| "another computer".to_owned(), |m| s(m, "name").to_owned())
    }

    /// Where a task runs, as it's said.
    pub fn where_is(&self, task: &str) -> String {
        self.machine_of(task).map_or_else(|| "This computer".to_owned(), |m| self.place_name(m))
    }

    /// The projects of the computer the next prompt runs on.
    pub fn projects(&self) -> &Projects {
        match &self.place {
            Place::Far(id) => self.far.get(id).map_or(&self.tasks.projects, |f| &f.tasks.projects),
            _ => &self.tasks.projects,
        }
    }

    /// The computers as this wisp lists them; the ones that are awake are followed.
    pub fn machines_came(&mut self, v: &Value) {
        self.machines = v.as_array().cloned().unwrap_or_default();
        let awake: Vec<String> = self.machines.iter().filter(|m| s(m, "state") == "online").map(|m| s(m, "id").to_owned()).collect();
        let gone: Vec<String> = self.far.keys().filter(|k| !awake.contains(k)).cloned().collect();
        for id in gone {
            self.far.remove(&id);
            self.tasks.rows.retain(|_, t| s(t, FROM) != id);
        }
        for id in awake {
            if self.far.contains_key(&id) {
                continue;
            }
            let link = Link::open(&format!("{}/api/peer/{id}", crate::state::url()), &["list", "config"]);
            if let Some(w) = &self.waker {
                link.waker(w);
            }
            self.far.insert(id, Far { link, tasks: Tasks::default() });
        }
        self.arrange();
    }

    /// Picks where the next task runs, waking that computer if it sleeps.
    pub fn pick_place(&mut self, p: Place) {
        self.pop = None;
        if let Place::Far(id) = &p
            && !self.far.contains_key(id)
        {
            self.link.cmd("machines.connect", json!({ "id": id }), For::Awake(id.clone()));
            self.say(format!("Waking {}", self.place_name(id)));
        }
        self.place = p;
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
                        self.far_ops(&id, list);
                        rest.push(News::Ops(mine));
                    }
                    News::State(_) => {}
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
    }

    fn take_in(&mut self, from: &str, id: String, mut row: Value) {
        if let Some(o) = row.as_object_mut() {
            o.insert(FROM.to_owned(), json!(from));
        }
        self.tasks.rows.insert(id, row);
    }

    /// Every task of that computer again: after its list came whole, or this computer's did and dropped them.
    fn join_far(&mut self, from: &str) {
        self.tasks.rows.retain(|_, t| s(t, FROM) != from);
        let Some(f) = self.far.get(from) else { return };
        let rows: Vec<(String, Value)> = f.tasks.rows.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        for (id, row) in rows {
            self.take_in(from, id, row);
        }
        self.arrange();
    }

    pub fn join_all(&mut self) {
        let ids: Vec<String> = self.far.keys().cloned().collect();
        for id in ids {
            self.join_far(&id);
        }
    }
}
