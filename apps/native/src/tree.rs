//! The task's folder as a list to walk through: the Files tab (ADR-0284). A folder opens under itself, and what the task
//! changed says so.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::link::For;
use crate::panel::Tab;
use crate::state::App;

/// More changed files than this open no folders by themselves.
const MANY: usize = 30;

/// A line of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leaf {
    /// a folder's has no slash at its end
    pub path: String,
    pub deep: usize,
    /// a folder, and whether it's open
    pub folder: Option<bool>,
    /// lines the task added and took out; a new file
    pub changed: Option<(u32, u32, bool)>,
}

#[derive(Debug, Default)]
pub struct Tree {
    pub rows: Vec<Leaf>,
    open: Option<BTreeSet<String>>,
    seen: Value,
}

type Changed<'a> = BTreeMap<&'a str, (u32, u32, bool)>;

/// The lines of a sorted list of files, folders first, with what's in those that are open.
fn rows(names: &[&str], under: &str, deep: usize, open: &BTreeSet<String>, changed: &Changed, out: &mut Vec<Leaf>) {
    let mut files = Vec::new();
    let mut rest = names;
    while let Some(first) = rest.first() {
        let Some((name, _)) = first[under.len()..].split_once('/') else {
            files.push(*first);
            rest = &rest[1..];
            continue;
        };
        let head = format!("{under}{name}/");
        let n = rest.iter().take_while(|x| x.starts_with(&head)).count();
        let path = head.trim_end_matches('/').to_owned();
        let is_open = open.contains(&path);
        out.push(Leaf { path, deep, folder: Some(is_open), changed: None });
        if is_open {
            rows(&rest[..n], &head, deep + 1, open, changed, out);
        }
        rest = &rest[n..];
    }
    out.extend(files.into_iter().map(|f| Leaf { path: f.to_owned(), deep, folder: None, changed: changed.get(f).copied() }));
}

impl App {
    /// The files are asked for when the tab is first seen, and again when the task changed some.
    pub(crate) fn read_tree(&mut self, id: &str, now: &Value) {
        if self.panel.tree.seen == *now {
            return;
        }
        self.panel.tree.seen = now.clone();
        self.on(id).cmd("worktrees.files", json!({ "id": id }), For::Names(id.to_owned()));
        self.lay_tree();
    }

    pub(crate) fn lay_tree(&mut self) {
        if !self.in_sight(Tab::Files) {
            return;
        }
        let Some(names) = self.names.get(self.draft_key()) else { return };
        let files = self.panel.files.as_deref();
        let changed: Changed =
            files.unwrap_or_default().iter().map(|f| (f.d.path.as_str(), (f.d.add, f.d.del, matches!(f.d.status, 'A' | '?')))).collect();
        // from the start it's open where the work is
        let open = self.panel.tree.open.clone().unwrap_or_else(|| {
            let of = changed.keys().filter(|_| changed.len() <= MANY);
            of.flat_map(|p| p.match_indices('/').map(|(i, _)| p[..i].to_owned())).collect()
        });
        // a folder and a file beside it: `a-b` sorts between `a` and `a/`, never inside `a/`
        let all: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut out = Vec::new();
        rows(&all, "", 0, &open, &changed, &mut out);
        if files.is_some() {
            self.panel.tree.open = Some(open);
        }
        self.panel.tree.rows = out;
    }

    pub fn fold_dir(&mut self, path: &str) {
        let open = self.panel.tree.open.get_or_insert_default();
        if !open.remove(path) {
            open.insert(path.to_owned());
        }
        self.lay_tree();
    }

    /// The file its agent is in now, as its live line says it.
    #[must_use]
    pub fn being_written(&self) -> Option<&str> {
        let t = self.task(self.draft_key()).filter(|t| s(t, "state") == "running")?;
        t.get("summary").map(|x| s(x, "live"))?.strip_prefix("Editing ").filter(|p| !p.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(open: &[&str]) -> Vec<String> {
        let names = ["Cargo.toml", "src-old/a.rs", "src/main.rs", "src/view/list.rs", "src/view/row.rs", "web/x.js"];
        let open = open.iter().map(|x| (*x).to_owned()).collect();
        let changed = BTreeMap::from([("src/view/list.rs", (3, 1, false))]);
        let mut out = Vec::new();
        rows(&names, "", 0, &open, &changed, &mut out);
        out.iter().map(|x| format!("{}{}{}", " ".repeat(x.deep), x.path, if x.changed.is_some() { " *" } else { "" })).collect()
    }

    #[test]
    fn folders_come_first_and_only_the_open_ones_show_what_is_in_them() {
        assert_eq!(seen(&[]), ["src-old", "src", "web", "Cargo.toml"]);
        assert_eq!(seen(&["src"]), ["src-old", "src", " src/view", " src/main.rs", "web", "Cargo.toml"]);
        let all = seen(&["src", "src/view"]);
        assert_eq!(all[2..5], [" src/view", "  src/view/list.rs *", "  src/view/row.rs"]);
        // one in a folder that's shut stays unseen
        assert_eq!(seen(&["src/view"]).len(), 4);
    }
}
