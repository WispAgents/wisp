//! A follow-up that goes to another computer. That computer's own checkout of the project (cloned when it has none) is
//! where the task goes on, as a new task that's told what was asked and what came of it. The one here stays as it was.

use serde_json::{Value, json};
use std::fmt::Write as _;
use wisp_view::model::s;

use crate::compose::{Extra, Place};
use crate::link::{Bytes, For, Link, Then};
use crate::reach::{Going, moved};
use crate::state::App;

/// The most of the last answer that goes along: the end of it says what's left to do.
const TOLD: usize = 6_000;

impl App {
    /// Where the open task's next message goes: the computer you picked, else the one it's on.
    pub fn goes_on(&self, id: &str) -> Place {
        self.moves.get(id).cloned().unwrap_or_else(|| self.place_of(id))
    }

    pub fn place_of(&self, id: &str) -> Place {
        self.machine_of(id).map_or(Place::Here, |m| Place::Far(m.to_owned()))
    }

    /// Whether the next message leaves the computer the task is on.
    pub fn crosses(&self, id: &str) -> bool {
        self.moves.get(id).is_some_and(|p| *p != self.place_of(id))
    }

    pub fn move_to(&mut self, id: &str, p: Place) {
        self.pop = None;
        self.wake_place(&p);
        if p == self.place_of(id) {
            self.moves.remove(id);
        } else {
            self.moves.insert(id.to_owned(), p);
        }
    }

    pub fn name_of(&self, p: &Place) -> String {
        match p {
            Place::Far(m) => self.place_name(m),
            _ => "This computer".to_owned(),
        }
    }

    fn link_to(&self, p: &Place) -> Option<Link> {
        match p {
            Place::Far(m) => self.far.get(m).map(|f| f.link.clone()),
            _ => Some(self.link.clone()),
        }
    }

    /// Sends these words to the picked computer. False: they stay in the box, and why is said.
    pub fn cross(&mut self, id: &str, text: &str, goal: Option<&str>, files: &[Value]) -> bool {
        let (to, Some(t)) = (self.goes_on(id), self.task(id).cloned()) else { return false };
        let name = self.project(&t);
        let path = s(&t, "cwd").to_owned();
        if path.is_empty() {
            self.say("This task has no project, so there's nothing to go on with there. Start a new one on it".to_owned());
            return false;
        }
        let run = self.run_of(id);
        let words = self.what_stands(id, &t, text);
        let mut args = json!({ "prompt": words, "agent": run.agent, "mode": s(&t, "mode"), "worktree": self.own_tree(&name) });
        for (k, v) in [("model", &run.model), ("effort", &run.effort)] {
            if !v.is_empty() {
                args[k] = json!(v);
            }
        }
        if let Some(g) = goal {
            args["goal"] = self.goal_with(g);
        }
        let going = Going {
            text: words,
            args,
            files: files.to_vec(),
            place: to.clone(),
            extra: Extra::default(),
            anyway: self.past.anyway,
            n: self.past.n,
            side: false,
        };
        self.off(id, text);
        self.fetch_from(id, name, path, going);
        true
    }

    /// A side discussion of `lead`, on the computer picked for it. The task itself goes on where it is.
    pub(crate) fn cross_side(&mut self, lead: &str, mut args: Value, files: Vec<Value>, n: u64) {
        let key = crate::beside::draft_of(lead);
        let Some(t) = self.task(lead).cloned() else { return };
        let (to, name, run) = (self.goes_on(&key), self.project(&t), self.run_of(&key));
        let from = self.where_is(lead);
        let on = if from == "This computer" { "another computer" } else { &from };
        let (asked, last) = self.said_there(lead);
        args["ext"] = json!({ "wisp.runtime": {
            "sideOf": { "id": lead, "title": s(&t, "title"), "on": on },
            "sideStands": stands(&asked, &last, s(&t, "branch")).trim(),
        } });
        // nothing there knows the task: what it runs as is said whole
        for (k, v) in [("agent", &run.agent), ("model", &run.model), ("effort", &run.effort), ("mode", &run.mode)] {
            if !v.is_empty() {
                args[k] = json!(v);
            }
        }
        args["mode"] = json!(self.mode_of(&key));
        let path = s(&t, "cwd").to_owned();
        let own = !path.is_empty() && self.own_tree(&name);
        args["worktree"] = json!(own);
        let going = Going { text: String::new(), args, files, place: to.clone(), extra: Extra::default(), anyway: false, n, side: true };
        if path.is_empty() {
            let (Some(from), Some(to)) = (self.link_to(&self.place_of(lead)), self.link_to(&to)) else {
                return self.sent_back(n, "That computer isn't here any more".to_owned());
            };
            return self.files_along(from, to, lead.to_owned(), String::new(), 0, going);
        }
        self.fetch_from(lead, name, path, going);
    }

    /// It begins there, beside the task it's about.
    fn side_there(lead: &str, to: &Link, cwd: &str, mut g: Going) {
        if !cwd.is_empty() {
            g.args["cwd"] = json!(cwd);
        }
        if !g.files.is_empty() {
            g.args["attachments"] = json!(g.files);
        }
        let now = crate::state::now_ms();
        let title = crate::ui::home::first_line(&crate::suggest::decoded(s(&g.args, "prompt")));
        let mut row = json!({
            "title": title, "state": "running", "status": "info", "turnCount": 0, "parentId": lead,
            "sideOf": g.args.pointer("/ext/wisp.runtime/sideOf"), "agent": g.args["agent"], "model": g.args["model"],
            "mode": g.args["mode"], "cwd": cwd, "createdAt": now, "updatedAt": now,
        });
        if let Place::Far(m) = &g.place {
            row[crate::far::FROM] = json!(m);
        }
        let made = Self::side_made(lead, g.n, Some(row));
        to.cmd("runtime.create", g.args, made);
    }

    /// Asks where the project comes from, then gets it there.
    fn fetch_from(&mut self, id: &str, name: String, path: String, going: Going) {
        let (to, place) = (going.place.clone(), self.name_of(&going.place));
        self.say(format!("Getting {name} ready on {place}"));
        let (me, n, cwd) = (id.to_owned(), going.n, path.clone());
        let came = Then::new(move |a: &mut Self, r: Result<Value, String>| {
            let v = match r {
                Ok(v) => v,
                Err(e) => return a.sent_back(n, e),
            };
            if s(&v, "origin").is_empty() {
                return a.sent_back(n, format!("{name} has no address to clone it from, so {place} can't get it"));
            }
            a.fetch_there(&me, &to, &name, &v, path, going);
        });
        self.on(id).cmd("git.origin", json!({ "path": cwd }), For::Then(came));
    }

    fn fetch_there(&mut self, id: &str, to: &Place, name: &str, from: &Value, path: String, going: Going) {
        let Some(link) = self.link_to(to) else { return self.sent_back(going.n, "That computer isn't here any more".to_owned()) };
        let theirs = match to {
            Place::Far(m) => self.far.get(m).map(|f| &f.tasks.projects),
            _ => Some(&self.tasks.projects),
        };
        let known: Vec<String> = theirs.into_iter().flat_map(|p| &p.list).map(|p| p.path.clone()).filter(|p| !p.is_empty()).collect();
        let args = json!({ "url": s(from, "origin"), "known": known });
        let root = if s(from, "root").is_empty() { path.clone() } else { s(from, "root").to_owned() };
        let (id, name, then) = (id.to_owned(), name.to_owned(), link.clone());
        let came = Then::new(move |a: &mut Self, r: Result<Value, String>| {
            let v = match r {
                Ok(v) => v,
                Err(e) => return a.sent_back(going.n, e),
            };
            let dir = s(&v, "dir").to_owned();
            if !known.contains(&dir) {
                then.cmd("runtime.projectAdd", json!({ "path": dir, "name": name }), For::Other);
            }
            let from = a.on(&id).clone();
            a.files_along(from, then, id, moved(&path, &root, &dir), 0, going);
        });
        link.cmd("git.checkout", args, For::Then(came));
    }

    /// The files you added are kept by the computer the task was on: each is sent over, then the task begins.
    fn files_along(&mut self, from: Link, to: Link, id: String, cwd: String, at: usize, mut going: Going) {
        let Some(f) = going.files.get(at).cloned() else {
            if going.side {
                return Self::side_there(&id, &to, &cwd, going);
            }
            // two agents on one job would undo each other
            if self.task(&id).is_some_and(|t| matches!(s(t, "state"), "running" | "starting" | "queued")) {
                self.stop(&id);
            }
            self.moves.remove(&id);
            return self.go_there(&cwd, going);
        };
        let (name, mime) = (s(&f, "name").to_owned(), s(&f, "mime").to_owned());
        from.clone().bytes(format!("/api/uploads/{}", s(&f, "id")), move |a: &mut Self, r| {
            let Ok(bytes) = r else {
                return a.sent_back(going.n, format!("{name} couldn't be read, so nothing was sent"));
            };
            let link = to.clone();
            let kept = Then::new(move |a: &mut Self, r: Result<Value, String>| match r {
                Ok(v) => {
                    going.files[at] = json!({ "id": s(&v, "id"), "name": s(&v, "name"), "mime": s(&v, "mime"), "size": v.get("size") });
                    a.files_along(from, to, id, cwd, at + 1, going);
                }
                Err(e) => a.sent_back(going.n, e),
            });
            link.upload(name, mime, Bytes::Here(bytes), For::Then(kept));
        });
    }

    /// What the agent there has to know: it has seen none of this.
    fn what_stands(&self, id: &str, t: &Value, text: &str) -> String {
        let (asked, last) = self.said_there(id);
        handed(&self.where_is(id), s(t, "title"), &asked, &last, s(t, "branch"), text)
    }

    /// What the task was first asked, and its last answer.
    fn said_there(&self, id: &str) -> (String, String) {
        let turns = self.turns_of(id);
        let asked = turns.first().map_or_else(String::new, |x| crate::suggest::decoded(&x.prompt));
        let last = turns.iter().rev().map(|x| x.answer.trim()).find(|x| !x.is_empty()).unwrap_or_default();
        (asked, last.to_owned())
    }
}

/// Your words, and which task they went on from: what the agent was told of it isn't yours to read again.
#[must_use]
pub fn went_on_from(said: &str) -> Option<(&str, &str)> {
    let (yours, rest) = said.split_once(MARK)?;
    Some((yours, rest.split_once("\", which ran on ")?.0))
}

const MARK: &str = "\n\n---\nThis goes on from the task \"";

fn handed(from: &str, title: &str, asked: &str, last: &str, branch: &str, text: &str) -> String {
    let from = if from == "This computer" { "another computer" } else { from };
    let mut out = format!("{text}{MARK}{title}\", which ran on {from}. You haven't seen it, so here is where it stands.");
    out.push_str(&stands(asked, last, branch));
    out.push_str("\n\nOnly what was pushed is here. Say so if something it changed is missing.");
    out
}

fn stands(asked: &str, last: &str, branch: &str) -> String {
    let mut out = String::new();
    if !asked.trim().is_empty() {
        let _ = write!(out, "\n\nIt began with:\n{}", asked.trim());
    }
    if !last.is_empty() {
        let skip = last.chars().count().saturating_sub(TOLD);
        let end: String = last.chars().skip(skip).collect();
        let _ = write!(out, "\n\nThe last answer there:\n{end}");
    }
    if !branch.is_empty() {
        let _ = write!(out, "\n\nIts work was on the branch `{branch}`. If origin has that branch, check it out first.");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{TOLD, handed, went_on_from};

    #[test]
    fn your_words_come_first_and_a_long_answer_keeps_its_end() {
        let long = format!("start{}the end", "x".repeat(TOLD));
        let x = handed("studio", "Fix login", "Fix the login page", &long, "wisp/fix-login", "Now add a test");
        assert!(x.starts_with("Now add a test\n"));
        assert!(x.contains("ran on studio") && x.contains("Fix the login page") && x.contains("the end\n") && !x.contains("start"));
        assert!(x.contains("`wisp/fix-login`"));
        assert_eq!(went_on_from(&x), Some(("Now add a test", "Fix login")));
        assert_eq!(went_on_from("Now add a test"), None);
        let bare = handed("This computer", "Hi", "", "", "", "go");
        assert!(bare.contains("ran on another computer") && !bare.contains("It began with") && !bare.contains("branch"));
    }
}
