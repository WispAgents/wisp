//! A project of yours on a computer that doesn't have it: that computer finds its own checkout of the same repo, or
//! clones it, keeps it among its projects, and the task starts there in the same folder.

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::compose::Place;
use crate::link::{For, Then};
use crate::state::App;

/// `dir` under `root` here, as it's called under `there`.
pub(crate) fn moved(dir: &str, root: &str, there: &str) -> String {
    let rest: Vec<&str> = dir.strip_prefix(root).unwrap_or_default().split(['/', '\\']).filter(|x| !x.is_empty()).collect();
    if rest.is_empty() { there.to_owned() } else { format!("{}/{}", there.trim_end_matches(['/', '\\']), rest.join("/")) }
}

/// A send on its way: its words, what it starts with, and the files that go along.
pub(crate) struct Going {
    pub text: String,
    pub args: Value,
    pub files: Vec<Value>,
    pub place: Place,
    pub extra: crate::compose::Extra,
    pub anyway: bool,
    pub n: u64,
    /// it starts a side discussion of the task, which goes on
    pub side: bool,
}

/// A project's remote is good for this long once fetched.
const EVERY: i64 = 30_000;
/// How long you write before its copy of the project is made ahead, and how long a pause starts that over.
const AHEAD: i64 = 1_500;
const GAP: i64 = 10_000;

/// The folder being written for, and when it was last fetched and made ahead.
#[derive(Debug, Default)]
pub struct Warm {
    path: String,
    since: i64,
    key: i64,
    fetched: i64,
    ahead: i64,
}

impl Warm {
    /// A key at `now` for the folder at `path`: whether to fetch it, and whether to make its copy ahead.
    fn on(&mut self, path: &str, now: i64) -> (bool, bool) {
        if self.path != path {
            *self = Self { path: path.to_owned(), since: now, key: now, ..Self::default() };
        } else if now - self.key > GAP {
            self.since = now;
        }
        self.key = now;
        let fetch = now - self.fetched >= EVERY;
        if fetch {
            self.fetched = now;
        }
        let ahead = now - self.since >= AHEAD && now - self.ahead >= EVERY;
        if ahead {
            self.ahead = now;
        }
        (fetch, ahead)
    }
}

impl App {
    /// While a new task is written its project is fetched, so sending waits for no network.
    pub fn warm(&mut self) {
        if let (true, Place::Sandbox(to)) = (self.starts(), self.place.clone()) {
            return self.warm_box(&to);
        }
        if !self.starts() || self.place != Place::Here || !self.own_tree(&self.pick.project) {
            return;
        }
        let Some(path) = self.projects().list.iter().find(|p| p.id == self.pick.project).map(|p| p.path.clone()) else { return };
        if path.is_empty() || self.drafts.get(self.draft_key()).is_none_or(|d| d.text.trim().is_empty()) {
            return;
        }
        let (fetch, ahead) = self.past.warm.on(&path, crate::state::now_ms());
        if fetch {
            self.link.cmd("worktrees.warm", json!({ "path": path }), For::Quiet);
        }
        if ahead {
            self.link.cmd("worktrees.warm", json!({ "path": path, "ahead": true, "mode": self.pick.mode }), For::Quiet);
        }
    }

    /// With a sandbox picked, one is made while you write, when Settings say so: sending then starts in seconds.
    fn warm_box(&mut self, to: &str) {
        if self.conf("sandbox.makeAhead").as_bool() != Some(true)
            || self.drafts.get(self.draft_key()).is_none_or(|d| d.text.trim().is_empty())
        {
            return;
        }
        let path = self.projects().list.iter().find(|p| p.id == self.pick.project).map_or_else(String::new, |p| p.path.clone());
        if !self.past.warm.on(&format!("box {to} {path}"), crate::state::now_ms()).0 {
            return;
        }
        let mut args = json!({});
        for (k, v) in [("cwd", path.as_str()), ("destination", to)] {
            if !v.is_empty() {
                args[k] = json!(v);
            }
        }
        self.link.cmd("sandbox.warm", args, For::Quiet);
    }

    /// Your projects the picked computer doesn't have, and their folders here.
    pub fn only_here(&self) -> Vec<(String, String)> {
        if !matches!(self.place, Place::Far(_)) {
            return Vec::new();
        }
        let theirs = &self.projects().list;
        let mine = self.tasks.projects.list.iter().filter(|p| !p.path.is_empty() && !theirs.iter().any(|t| t.id == p.id));
        mine.map(|p| (p.id.clone(), p.path.clone())).collect()
    }

    /// The picked project's folder here, when the picked computer has to get it first.
    pub fn to_set_up(&self) -> Option<String> {
        self.only_here().into_iter().find(|p| p.0 == self.pick.project).map(|p| p.1)
    }

    /// Gets the project there, then sends. What fails puts the words back in the box.
    pub fn set_up_then(&mut self, path: &str, text: &str, args: Value, files: &[Value]) {
        let Place::Far(id) = self.place.clone() else { return };
        let (name, place) = (self.pick.project.clone(), self.place_name(&id));
        self.say(format!("Getting {name} ready on {place}"));
        let going = Going {
            text: text.to_owned(),
            args,
            files: files.to_vec(),
            place: self.place.clone(),
            extra: self.extra.clone(),
            anyway: self.past.anyway,
            n: self.past.n,
            side: false,
        };
        let (here, n) = (path.to_owned(), self.past.n);
        let came = Then::new(move |me: &mut Self, r: Result<Value, String>| {
            let v = match r {
                Ok(v) => v,
                Err(e) => return me.sent_back(n, e),
            };
            if s(&v, "origin").is_empty() {
                return me.sent_back(n, format!("{name} has no address to clone it from, so {place} can't get it"));
            }
            me.check_out(&id, &name, &v, here, going);
        });
        self.link.cmd("git.origin", json!({ "path": path }), For::Then(came));
    }

    fn check_out(&mut self, id: &str, name: &str, from: &Value, path: String, going: Going) {
        let Some(f) = self.far.get(id) else { return self.sent_back(going.n, "That computer isn't here any more".to_owned()) };
        let known: Vec<String> = f.tasks.projects.list.iter().map(|p| p.path.clone()).filter(|p| !p.is_empty()).collect();
        let args = json!({ "url": s(from, "origin"), "known": known });
        let root = if s(from, "root").is_empty() { path.clone() } else { s(from, "root").to_owned() };
        let (id, name) = (id.to_owned(), name.to_owned());
        let came = Then::new(move |me: &mut Self, r: Result<Value, String>| {
            let v = match r {
                Ok(v) => v,
                Err(e) => return me.sent_back(going.n, e),
            };
            let dir = s(&v, "dir").to_owned();
            if !known.contains(&dir)
                && let Some(f) = me.far.get(&id)
            {
                f.link.cmd("runtime.projectAdd", json!({ "path": dir, "name": name }), For::Other);
            }
            me.go_there(&moved(&path, &root, &dir), going);
        });
        f.link.cmd("git.checkout", args, For::Then(came));
    }

    /// The send as it was when you pressed it, in the folder that computer has now.
    pub(crate) fn go_there(&mut self, cwd: &str, mut g: Going) {
        g.args["cwd"] = json!(cwd);
        std::mem::swap(&mut self.place, &mut g.place);
        std::mem::swap(&mut self.extra, &mut g.extra);
        std::mem::swap(&mut self.past.anyway, &mut g.anyway);
        std::mem::swap(&mut self.past.n, &mut g.n);
        self.go_new(&g.text, g.args, &g.files);
        self.past.n = g.n;
        (self.place, self.extra, self.past.anyway) = (g.place, g.extra, g.anyway);
    }
}

#[cfg(test)]
mod tests {
    use super::{Warm, moved};

    #[test]
    fn a_project_is_fetched_once_a_while_and_made_ahead_after_some_words() {
        let mut w = Warm::default();
        assert_eq!(w.on("/a", 100_000), (true, false));
        assert_eq!(w.on("/a", 100_500), (false, false));
        assert_eq!(w.on("/a", 101_600), (false, true));
        assert_eq!(w.on("/a", 102_000), (false, false));
        assert_eq!(w.on("/b", 102_100), (true, false));
        assert_eq!(w.on("/a", 131_000), (true, false));
    }

    #[test]
    fn a_folder_keeps_its_place_in_the_other_checkout() {
        assert_eq!(moved("/me/code/web", "/me/code/web", "/srv/web"), "/srv/web");
        assert_eq!(moved("/me/code/web/apps/site", "/me/code/web", "/srv/web/"), "/srv/web/apps/site");
        assert_eq!(moved("C:\\code\\web\\apps", "C:\\code\\web", "/srv/web"), "/srv/web/apps");
    }
}
