//! Adding a project: a folder you type or choose, one an agent already worked in, or a repo to clone.

use rune::{FileDialogOptions, TextEdit, Tx};
use serde_json::{Value, json};
use wisp_view::model::s;

use crate::link::{For, Then};
use crate::projects::is_repo;
use crate::state::App;
use crate::ui::Card;

#[derive(Default)]
pub struct Adding {
    pub q: TextEdit,
    pub at: usize,
    /// folders the typed path could go on to
    folders: Vec<String>,
    /// a folder being added or a repo being cloned
    pub busy: Option<String>,
    pub bad: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub name: String,
    pub under: String,
    /// a folder, or the address of a repo
    pub what: String,
    pub repo: bool,
}

/// It's a path being typed, not a name to look for.
fn path_like(q: &str) -> bool {
    q.starts_with(['/', '~', '.'])
}

fn last(path: &str) -> String {
    path.trim_end_matches('/').rsplit('/').next().unwrap_or(path).to_owned()
}

impl App {
    pub fn new_project(&mut self, _: &mut Tx) {
        self.find_dir = Adding::default();
        self.card = Some(Card::Adding);
        self.pop = None;
        self.focus = Some("adding");
        let known: Vec<String> = self.projects().list.iter().map(|p| p.path.clone()).collect();
        for (key, cmd, args) in [("found", "runtime.discover", json!({})), ("hub", "git.githubRepos", json!({ "paths": known }))] {
            let key = key.to_owned();
            self.offers.remove(&key);
            let done = Then::new(move |me: &mut Self, r: Result<Value, String>| {
                me.offers.insert(key, r.ok().and_then(|v| v.as_array().cloned()).unwrap_or_default());
            });
            self.there().cmd(cmd, args, For::Then(done));
        }
    }

    pub fn adding_typed(&mut self) {
        let q = self.find_dir.q.text.trim().to_owned();
        self.find_dir.at = 0;
        self.find_dir.bad.clear();
        if !path_like(&q) {
            self.find_dir.folders.clear();
            return;
        }
        let done = Then::new(|me: &mut Self, r: Result<Value, String>| {
            let list = r.ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
            me.find_dir.folders = list.iter().filter_map(Value::as_str).map(str::to_owned).collect();
        });
        self.there().cmd("runtime.folders", json!({ "q": q }), For::Then(done));
    }

    /// What can be picked now: the folders a path goes on to, else the folders and repos known by that name.
    #[must_use]
    pub fn adding_offers(&self) -> Vec<Offer> {
        let q = self.find_dir.q.text.trim().to_lowercase();
        if path_like(&q) {
            let one = |p: &String| Offer { name: last(p), under: p.clone(), what: p.clone(), repo: false };
            return self.find_dir.folders.iter().take(12).map(one).collect();
        }
        let list = |k: &str| self.offers.get(k).into_iter().flatten();
        let had: Vec<&str> = self.projects().list.iter().map(|p| p.path.as_str()).collect();
        let found = list("found").filter(|x| !had.contains(&s(x, "path"))).map(|x| Offer {
            name: if s(x, "name").is_empty() { last(s(x, "path")) } else { s(x, "name").to_owned() },
            under: s(x, "path").to_owned(),
            what: s(x, "path").to_owned(),
            repo: false,
        });
        let hub = list("hub").map(|x| Offer {
            name: s(x, "repo").to_owned(),
            under: s(x, "description").to_owned(),
            what: s(x, "url").to_owned(),
            repo: true,
        });
        let fits = |o: &Offer| q.is_empty() || o.name.to_lowercase().contains(&q) || o.under.to_lowercase().contains(&q);
        found.filter(fits).take(8).chain(hub.filter(fits).take(20)).collect()
    }

    pub fn move_adding(&mut self, by: isize) {
        let n = self.adding_offers().len();
        if n > 0 {
            self.find_dir.at = (self.find_dir.at.cast_signed() + by).rem_euclid(n.cast_signed()).cast_unsigned();
        }
    }

    /// Tab goes on with the folder that's lit; Return adds what's typed, or the one that's lit when that's only a name.
    pub fn enter_adding(&mut self, on: bool) {
        let q = self.find_dir.q.text.trim().to_owned();
        let lit = self.adding_offers().get(self.find_dir.at).cloned();
        match lit {
            Some(o) if on && !o.repo => {
                self.find_dir.q = TextEdit::new(format!("{}/", o.what.trim_end_matches('/')));
                self.adding_typed();
            }
            _ if on => {}
            Some(o) if !path_like(&q) && !is_repo(&q) => self.add_project(&o.what),
            _ if q.is_empty() => {}
            _ => self.add_project(&q),
        }
    }

    pub fn choose_folder(tx: &mut Tx) {
        tx.open_folder(FileDialogOptions::default(), |a: &mut Self, r, _: &mut Tx| {
            if let Ok(Some(p)) = r {
                a.add_project(&p.to_string_lossy());
            }
        });
    }

    pub fn add_project(&mut self, what: &str) {
        if self.find_dir.busy.is_some() {
            return;
        }
        self.find_dir.bad.clear();
        self.find_dir.busy = Some(what.to_owned());
        if !is_repo(what) {
            return self.take_folder(what);
        }
        let done = Then::new(|me: &mut Self, r: Result<Value, String>| match r {
            Ok(v) => me.take_folder(s(&v, "dir")),
            Err(e) => (me.find_dir.busy, me.find_dir.bad) = (None, e),
        });
        self.there().cmd("git.clone", json!({ "url": what }), For::Then(done));
    }

    fn take_folder(&mut self, path: &str) {
        let done = Then::new(|me: &mut Self, r: Result<Value, String>| match r {
            Ok(v) => {
                me.find_dir.busy = None;
                if me.card == Some(Card::Adding) {
                    me.card = None;
                }
                let name = s(&v, "name").to_owned();
                me.say(if v.get("created") == Some(&Value::Bool(false)) {
                    format!("It's already here, as {name}")
                } else {
                    format!("Added {name}")
                });
                // the next task is for it
                me.pick.project = name;
                me.picked = true;
                me.ask_declared("project");
                if me.writes_here() {
                    me.focus = Some("prompt");
                }
            }
            Err(e) => (me.find_dir.busy, me.find_dir.bad) = (None, e),
        });
        self.there().cmd("runtime.projectAdd", json!({ "path": path }), For::Then(done));
    }
}
