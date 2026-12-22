//! What settled tasks leave behind: their folders and sandboxes, and whether to remove them.

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::link::{For, Then};
use crate::state::App;
use crate::ui::Card;

/// A folder or a sandbox a settled task has no more use for.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Left {
    pub task: String,
    pub name: String,
    /// the folder; empty for a sandbox
    pub path: String,
    /// the sandbox's computer; empty for a folder
    pub machine: String,
    /// what goes with it. None: it couldn't be read
    pub only: Option<u64>,
    /// files never committed, first ones by name
    pub files: Vec<String>,
    pub loose: u64,
    pub unpushed: u64,
    pub pr: Option<(u64, String)>,
    pub size: Option<f64>,
    pub ticked: bool,
    /// its files are shown
    pub open: bool,
}

impl Left {
    /// Removing it loses work, or might.
    #[must_use]
    pub fn holds(&self) -> bool {
        self.only != Some(0)
    }

    #[must_use]
    pub fn says(&self) -> String {
        let many = |n: u64, one: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") };
        if self.only.is_none() {
            return if self.machine.is_empty() {
                "Git can't read it, so it may hold work"
            } else {
                "Can't be reached, so it may hold work"
            }
            .to_owned();
        }
        if self.loose > 0 {
            return many(self.loose, "uncommitted file");
        }
        if self.holds() {
            return if self.machine.is_empty() { "Holds commits on no branch" } else { "Holds changes that aren't pushed" }.to_owned();
        }
        if let Some((n, state)) = &self.pr {
            let at = match state.as_str() {
                "MERGED" => "merged",
                "CLOSED" => "closed",
                _ => "open",
            };
            return format!("#{n} is {at}");
        }
        if self.unpushed > 0 {
            return format!("{} not pushed, kept on its branch", many(self.unpushed, "commit"));
        }
        "Nothing is lost".to_owned()
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Leaving {
    pub list: Vec<Left>,
    /// do the same from now on
    pub always: bool,
}

fn folder(x: &Value) -> Left {
    let n = |k: &str| x.get(k).and_then(Value::as_u64);
    let only = n("only");
    Left {
        task: s(x, "task").to_owned(),
        name: s(x, "title").to_owned(),
        path: s(x, "path").to_owned(),
        only,
        files: x.get("files").and_then(Value::as_array).into_iter().flatten().map(|f| s(f, "path").to_owned()).collect(),
        loose: n("uncommitted").unwrap_or(0),
        unpushed: n("unpushed").unwrap_or(0),
        pr: x.get("pr").filter(|p| p.is_object()).map(|p| (p["number"].as_u64().unwrap_or(0), s(p, "state").to_owned())),
        size: x.get("size").and_then(Value::as_f64),
        ticked: only == Some(0),
        ..Left::default()
    }
}

fn sandbox(x: &Value, task: &str) -> Left {
    let loose = x.get("uncommitted").and_then(Value::as_u64).unwrap_or(0);
    let only = x.get("holds").and_then(Value::as_bool).map(|h| if h { loose.max(1) } else { 0 });
    let name = if s(x, "owner") == "judges" { "Its judges' sandbox" } else { "Its sandbox" };
    Left {
        task: task.to_owned(),
        name: name.to_owned(),
        machine: s(x, "machine").to_owned(),
        only,
        loose,
        ticked: only == Some(0),
        ..Left::default()
    }
}

/// What happens to each by the setting: (gone, kept, asked about). Work is never lost without asking.
#[must_use]
pub fn plan(on_done: &str, rows: Vec<Left>) -> (Vec<Left>, Vec<Left>, Vec<Left>) {
    match on_done {
        "keep" => (Vec::new(), rows, Vec::new()),
        "remove" => {
            let (ask, go) = rows.into_iter().partition(Left::holds);
            (go, Vec::new(), ask)
        }
        _ => (Vec::new(), Vec::new(), rows),
    }
}

impl App {
    /// The wisp has settled it: what does it leave?
    pub(crate) fn look_left(&mut self, id: &str) {
        let task = id.to_owned();
        self.then(id, "worktrees.done.list", json!({ "sessionId": id, "sizes": false }), move |me, r| {
            let Ok(v) = r else { return };
            let rows = v.get("folders").and_then(Value::as_array).into_iter().flatten().map(folder).collect();
            me.leaves(&task, s(&v, "onDone"), rows);
        });
        let task = id.to_owned();
        let done = Then::new(move |me: &mut Self, r: Result<Value, String>| {
            let Ok(v) = r else { return };
            let rows: Vec<Left> = v.get("sandboxes").and_then(Value::as_array).into_iter().flatten().map(|x| sandbox(x, &task)).collect();
            let how = me.conf("worktrees.onDone").as_str().unwrap_or("ask").to_owned();
            me.leaves(&task, &how, rows);
        });
        self.link.cmd("sandbox.ofTask", json!({ "task": id }), For::Then(done));
    }

    fn leaves(&mut self, task: &str, how: &str, rows: Vec<Left>) {
        // taken back meanwhile: it needs them again
        if rows.is_empty() || self.task(task).is_none_or(|t| s(t, "state") != "done") {
            return;
        }
        let (gone, kept, ask) = plan(how, rows);
        self.keep_left(&kept);
        self.drop_left(&gone);
        if ask.is_empty() {
            return;
        }
        let had = self.leaving.get_or_insert_default();
        for x in ask {
            if !had.list.iter().any(|y| (&y.path, &y.machine) == (&x.path, &x.machine)) {
                had.list.push(x);
            }
        }
        if self.card.is_none() {
            self.card = Some(Card::Leaving);
        }
        // how big each is takes git and the disk a while
        self.then(task, "worktrees.done.list", json!({ "sessionId": task, "sizes": true }), |me, r| {
            let (Ok(v), Some(now)) = (r, &mut me.leaving) else { return };
            for x in v.get("folders").and_then(Value::as_array).into_iter().flatten().map(folder) {
                if let Some(y) = now.list.iter_mut().find(|y| y.path == x.path) {
                    y.size = x.size;
                }
            }
        });
    }

    fn keep_left(&mut self, rows: &[Left]) {
        for x in rows.iter().filter(|x| !x.path.is_empty()) {
            self.on(&x.task).cmd("worktrees.done.apply", json!({ "sessionId": x.task, "keep": [x.path] }), For::Other);
        }
    }

    fn drop_left(&mut self, rows: &[Left]) {
        for x in rows {
            if !x.machine.is_empty() {
                self.link.cmd("sandbox.drop", json!({ "machine": x.machine }), For::Said(String::new()));
                continue;
            }
            let force: Vec<&str> = x.holds().then_some(x.path.as_str()).into_iter().collect();
            let name = x.name.clone();
            let args = json!({ "sessionId": x.task, "remove": [x.path], "force": force });
            self.then(&x.task, "worktrees.done.apply", args, move |me, r| {
                let bad = match &r {
                    Err(e) => Some(e.clone()),
                    Ok(v) => v.pointer("/failed/0").map(|f| s(f, "error").to_owned()),
                };
                if let Some(e) = bad {
                    me.say(format!("“{name}” kept its folder: {e}"));
                }
            });
        }
    }

    /// The answer: remove what's ticked, or keep all of them.
    pub fn answer_left(&mut self, remove: bool) {
        let Some(x) = self.leaving.take() else { return };
        self.card = None;
        if x.always {
            self.set("worktrees.onDone", &json!(if remove { "remove" } else { "keep" }));
        }
        if !remove {
            return self.keep_left(&x.list);
        }
        let go: Vec<Left> = x.list.into_iter().filter(|y| y.ticked).collect();
        self.drop_left(&go);
        self.say(if go.len() == 1 { "Removed".to_owned() } else { format!("Removed {}", go.len()) });
    }

    /// A task is back: what it left is its own again.
    pub(crate) fn not_left(&mut self, task: &str) {
        let Some(x) = &mut self.leaving else { return };
        x.list.retain(|y| y.task != task);
        if x.list.is_empty() {
            self.leaving = None;
            if self.card == Some(Card::Leaving) {
                self.card = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_is_never_lost_without_asking() {
        let clean = folder(&json!({ "path": "/a", "only": 0, "uncommitted": 0, "title": "A", "task": "t" }));
        let dirty = folder(&json!({ "path": "/b", "only": 2, "uncommitted": 2, "title": "B", "task": "t" }));
        let blind = sandbox(&json!({ "machine": "m", "holds": null }), "t");
        assert!(clean.ticked && !dirty.ticked && !blind.ticked);
        assert_eq!(clean.says(), "Nothing is lost");
        assert_eq!(dirty.says(), "2 uncommitted files");
        let all = vec![clean.clone(), dirty.clone(), blind.clone()];
        assert_eq!(plan("remove", all.clone()), (vec![clean], vec![], vec![dirty, blind]));
        assert_eq!(plan("keep", all.clone()).1.len(), 3);
        assert_eq!(plan("ask", all).2.len(), 3);
    }
}
