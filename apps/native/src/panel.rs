//! The panel beside a task: what changed in its files, and its pull requests and runs. Closed until asked for; read when
//! it opens, and again when the task's files or its pull request move.

use std::collections::BTreeSet;

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::link::For;
use crate::state::App;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Changes,
    Ship,
    Preview,
    Shell,
    /// a side discussion
    Side,
}

/// Rows the first read brings: past them a file comes without its rows, read when it's opened.
const ROWS: u32 = 2_000;

#[derive(Debug, Clone, Default)]
pub struct File {
    pub path: String,
    pub add: i64,
    pub del: i64,
    /// why there's nothing to show under it: a binary, a file with its secrets masked
    pub note: &'static str,
    /// its rows weren't sent yet
    pub held: bool,
    pub more: i64,
    pub rows: Vec<Line>,
}

#[derive(Debug, Clone, Default)]
pub struct Line {
    /// `+`, `-`, ` `, or `…` for unchanged lines left out
    pub op: char,
    pub text: String,
}

/// One row of the list as it's drawn: every row has its own height, so a list of any length scrolls the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum At {
    Head(usize),
    Row(usize, usize),
    Say(usize),
    Gap,
}

#[derive(Debug, Default)]
pub struct Panel {
    pub tab: Option<Tab>,
    /// its width once dragged
    pub w: Option<f32>,
    pub files: Option<Vec<File>>,
    /// why there are none: the folder isn't a repo, or the wisp said no
    pub none: String,
    pub open: BTreeSet<String>,
    pub at: Vec<At>,
    pub prs: Option<Vec<Value>>,
    /// a pull request not opened yet: its title and words, as wisp wrote them
    pub draft: Option<Draft>,
    /// what the files were like when last read (the row's counts and state): different means read again
    pub seen: Value,
    pub busy: bool,
    /// the file an answer pointed at: it opens, first in the list, once the files are read
    pub want: String,
}

#[derive(Debug)]
pub struct Draft {
    pub title: rune::TextEdit,
    pub body: rune::TextEdit,
    pub branch: String,
    pub base: String,
}

fn n(v: &Value, k: &str) -> i64 {
    v.get(k).and_then(Value::as_i64).unwrap_or(0)
}

fn yes(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool) == Some(true)
}

fn file(v: &Value) -> File {
    let rows = v.get("rows").and_then(Value::as_array).into_iter().flatten();
    File {
        path: s(v, "path").to_owned(),
        add: n(v, "add"),
        del: n(v, "del"),
        note: if yes(v, "binary") {
            "Not text"
        } else if yes(v, "masked") {
            "Secrets hidden"
        } else {
            ""
        },
        held: yes(v, "held"),
        more: n(v, "more"),
        rows: rows
            .map(|r| {
                let op = s(r, "op").chars().next().unwrap_or(' ');
                let text = if op == '…' { format!("{} lines the same", n(r, "count")) } else { s(r, "text").replace('\t', "    ") };
                Line { op, text }
            })
            .collect(),
    }
}

impl Panel {
    /// The list again, after files came or one was folded.
    fn lay(&mut self) {
        self.at.clear();
        for (i, f) in self.files.iter().flatten().enumerate() {
            self.at.push(At::Head(i));
            if !self.open.contains(&f.path) {
                continue;
            }
            self.at.extend((0..f.rows.len()).map(|r| At::Row(i, r)));
            if f.held || f.more > 0 || (f.rows.is_empty() && !f.note.is_empty()) {
                self.at.push(At::Say(i));
            }
            self.at.push(At::Gap);
        }
    }

    fn files_came(&mut self, v: &Value) {
        let Some(all) = v.pointer("/body/files").and_then(Value::as_array) else {
            self.none = if v.is_null() { "This folder isn't a git repository.".to_owned() } else { String::new() };
            self.files = Some(Vec::new());
            self.lay();
            return;
        };
        let first = self.files.is_none();
        self.none.clear();
        let files: Vec<File> = all.iter().map(file).collect();
        if first {
            // a small change shows whole; a big one is a list of files to open
            self.open = files.iter().filter(|f| !f.held && files.len() <= 12).map(|f| f.path.clone()).collect();
        }
        self.files = Some(files);
        self.lay();
    }

    fn file_came(&mut self, v: &Value) {
        let Some(one) = v.pointer("/body/files/0").map(file) else { return };
        if let Some(f) = self.files.iter_mut().flatten().find(|f| f.path == one.path) {
            *f = File { held: false, ..one };
        }
        self.lay();
    }
}

impl App {
    /// The open task's folder, and the ref its work left from.
    pub fn work(&self) -> Option<(String, String)> {
        let o = self.open.as_ref()?;
        let session = o.session();
        let tree = session.pointer("/ext/wisp.worktrees");
        let of = |k: &str| tree.map(|t| s(t, k)).filter(|x| !x.is_empty()).map(str::to_owned);
        let cwd = of("path").or_else(|| Some(s(&session, "cwd").to_owned())).filter(|c| !c.is_empty())?;
        Some((cwd, of("baseRef").unwrap_or_else(|| "HEAD".to_owned())))
    }

    pub fn show(&mut self, tab: Option<Tab>) {
        if self.preview.pointing && tab != Some(Tab::Preview) {
            self.nav.before = None;
            self.end_design();
        }
        self.panel.tab = tab;
        self.panel.seen = Value::Null;
        self.read_panel();
    }

    /// The button in the header, and `]`: open where there's something to see, or put it away.
    pub fn toggle_panel(&mut self) {
        self.show(if self.panel.tab.is_some() { None } else { Some(Tab::Changes) });
    }

    /// Asks again when what it shows has moved since; called after every batch of news.
    pub fn read_panel(&mut self) {
        let Some(tab) = self.panel.tab else { return };
        self.shell_here();
        let id = self.draft_key().to_owned();
        let Some(t) = self.task(&id) else { return };
        let get = |k: &str| t.get(k).cloned().unwrap_or(Value::Null);
        let now = match tab {
            Tab::Changes => json!(["c", get("changed"), get("state"), get("turnCount")]),
            Tab::Ship => json!(["p", get("pr"), get("prs"), get("toShip")]),
            Tab::Preview => json!(["v", crate::preview::row_of(t)]),
            Tab::Shell | Tab::Side => return,
        };
        if self.panel.seen == now || self.panel.busy {
            return;
        }
        match tab {
            // its page and its app are asked about each time the row says something new, never waited for
            Tab::Preview => {
                self.panel.seen = now;
                return self.read_preview(&id);
            }
            Tab::Shell | Tab::Side => return,
            Tab::Changes => {
                let Some((path, base)) = self.work() else { return };
                self.on(&id).cmd("git.changes", json!({ "path": path, "base": base, "rowsMax": ROWS, "inline": true }), For::Files(id));
            }
            Tab::Ship if ship_items(t).is_empty() => {
                self.on(&id).cmd("ship.view", json!({ "session": id }), For::Draft(id));
            }
            Tab::Ship => self.on(&id).cmd("ship.details", json!({ "session": id }), For::Prs(id)),
        }
        self.panel.busy = true;
        self.panel.seen = now;
    }

    pub fn panel_came(&mut self, why: For, r: Result<Value, String>) {
        let now = self.draft_key().to_owned();
        match why {
            For::Files(id) | For::Prs(id) | For::Draft(id) if id != now => {}
            For::Files(_) => {
                self.panel.busy = false;
                match r {
                    Ok(v) => {
                        self.panel.files_came(&v);
                        self.want_file();
                    }
                    Err(e) => {
                        self.panel.files = Some(Vec::new());
                        self.panel.none = e;
                        self.panel.lay();
                    }
                }
            }
            For::File(id) => {
                if let (true, Ok(v)) = (id == now, r) {
                    self.panel.file_came(&v);
                }
            }
            For::Prs(_) => {
                self.panel.busy = false;
                match r {
                    Ok(v) => self.panel.prs = v.as_array().cloned(),
                    Err(e) => self.panel.none = e,
                }
            }
            For::Draft(_) => {
                self.panel.busy = false;
                match r {
                    Ok(v) if self.panel.draft.is_none() => {
                        self.panel.draft = Some(Draft {
                            title: rune::TextEdit::new(s(&v, "title")),
                            body: rune::TextEdit::new(s(&v, "body")),
                            branch: s(&v, "branch").to_owned(),
                            base: s(&v, "base").to_owned(),
                        });
                    }
                    Err(e) => self.panel.none = e,
                    Ok(_) => {}
                }
            }
            _ => {}
        }
    }

    /// A file an answer names, opened in Changes.
    pub fn show_file(&mut self, path: &str) {
        path.clone_into(&mut self.panel.want);
        self.show(Some(Tab::Changes));
        self.want_file();
    }

    fn want_file(&mut self) {
        let want = std::mem::take(&mut self.panel.want);
        if want.is_empty() {
            return;
        }
        let Some(files) = &mut self.panel.files else {
            self.panel.want = want;
            return;
        };
        let Some(i) =
            files.iter().position(|f| f.path == want || f.path.ends_with(&format!("/{want}")) || want.ends_with(&format!("/{}", f.path)))
        else {
            self.panel.lay();
            return self.say("That file has no changes any more".to_owned());
        };
        let f = files.remove(i);
        let shut = !self.panel.open.contains(&f.path);
        files.insert(0, f);
        self.panel.lay();
        if shut {
            self.fold_file(0);
        }
    }

    pub fn fold_file(&mut self, i: usize) {
        let Some(f) = self.panel.files.iter().flatten().nth(i) else { return };
        let (path, held) = (f.path.clone(), f.held);
        if !self.panel.open.remove(&path) {
            self.panel.open.insert(path.clone());
            if held && let Some((dir, base)) = self.work() {
                let id = self.draft_key().to_owned();
                self.on(&id).cmd("git.changes", json!({ "path": dir, "base": base, "only": [path], "inline": true }), For::File(id));
            }
        }
        self.panel.lay();
    }

    pub fn open_pr(&mut self) {
        let id = self.draft_key().to_owned();
        let Some(d) = &self.panel.draft else { return };
        let title = d.title.text.trim().to_owned();
        if title.is_empty() || self.panel.busy {
            return;
        }
        self.panel.busy = true;
        self.on(&id).cmd("ship.ship", json!({ "session": id, "title": title, "body": d.body.text }), For::Shipped(id));
    }

    pub fn merge(&mut self, id: &str) {
        self.on(id).cmd("ship.merge", json!({ "session": id }), For::Said("Merged".to_owned()));
        self.say("Merging".to_owned());
    }

    /// Asks the task's agent to fix what stops its pull request.
    pub fn fix(&mut self, id: &str, number: i64, conflict: bool) {
        if conflict {
            self.on(id).cmd("ship.fix_conflicts", json!({ "session": id }), For::Other);
        } else {
            self.answer(id, None, &format!("Fix the failing checks on pull request #{number}, then push."));
        }
    }
}

/// Where a pull request or a run stands, worst first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stand {
    Conflict,
    Failed,
    Running,
    Ready,
    Open,
    Ran,
    Merged,
    Closed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// 0 for a run
    pub number: i64,
    pub stand: Stand,
    pub words: String,
    pub url: String,
}

#[must_use]
pub fn pr_item(p: &Value) -> Item {
    let c = |k: &str| p.pointer("/checks").map_or(0, |c| n(c, k));
    let (pass, fail, wait) = (c("pass"), c("fail"), c("pending"));
    let (stand, words) = match s(p, "state") {
        "MERGED" => (Stand::Merged, "Merged".to_owned()),
        "CLOSED" => (Stand::Closed, "Closed".to_owned()),
        _ if yes(p, "conflict") => (Stand::Conflict, format!("Conflicts with {}", s(p, "base"))),
        _ if fail > 0 => (Stand::Failed, if fail == 1 { "A check failed".to_owned() } else { format!("{fail} checks failed") }),
        _ if wait > 0 => (Stand::Running, format!("Checks are running, {pass} of {} passed", pass + wait)),
        _ if yes(p, "draft") => (Stand::Open, "Draft".to_owned()),
        _ if s(p, "review") == "CHANGES_REQUESTED" => (Stand::Open, "Changes asked for".to_owned()),
        _ if s(p, "review") == "REVIEW_REQUIRED" => (Stand::Open, "Waiting for a review".to_owned()),
        _ => (Stand::Ready, "Ready to merge".to_owned()),
    };
    Item { number: n(p, "number"), stand, words, url: s(p, "url").to_owned() }
}

#[must_use]
pub fn run_item(u: &Value) -> Item {
    let name = if s(u, "workflow").is_empty() { "Run" } else { s(u, "workflow").rsplit('/').next().unwrap_or("Run") };
    let (stand, words) = match (s(u, "status"), s(u, "conclusion")) {
        ("completed", "success") => (Stand::Ran, format!("{name} finished")),
        ("completed", _) => (Stand::Failed, format!("{name} failed")),
        _ => (Stand::Running, format!("{name} is running")),
    };
    Item { number: 0, stand, words, url: s(u, "url").to_owned() }
}

/// The task's pull requests and runs, the one most worth knowing first.
pub fn ship_items(t: &Value) -> Vec<Item> {
    let list = |k: &str| t.get(k).and_then(Value::as_array).into_iter().flatten();
    let mut out: Vec<Item> = Vec::new();
    let one = t.get("pr").filter(|p| p.is_object()).into_iter();
    for p in one.chain(list("prs").map(|x| x.get("pr").unwrap_or(x))).filter(|p| n(p, "number") > 0) {
        let i = pr_item(p);
        if !out.iter().any(|x| x.url == i.url) {
            out.push(i);
        }
    }
    out.extend(list("runs").map(run_item));
    out.sort_by_key(|i| i.stand);
    out
}

/// There's work here to open a pull request with, and none yet.
#[must_use]
pub fn can_ship(t: &Value) -> bool {
    let left = t.get("toShip").map_or(0, |x| n(x, "ahead") + n(x, "dirty"));
    left > 0 && !ship_items(t).iter().any(|i| i.number > 0 && i.stand < Stand::Ran)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{At, Panel, Stand, can_ship, ship_items};

    fn pr(n: i64, state: &str, pass: i64, fail: i64, pending: i64) -> Value {
        json!({ "number": n, "state": state, "url": format!("u{n}"), "base": "main", "checks": { "pass": pass, "fail": fail, "pending": pending } })
    }

    #[test]
    fn what_most_needs_knowing_comes_first_and_each_pull_request_once() {
        let t = json!({ "pr": pr(1, "MERGED", 3, 0, 0), "prs": [{ "repo": "a", "pr": pr(1, "MERGED", 3, 0, 0) }, { "repo": "b", "pr": pr(2, "OPEN", 5, 0, 3) }],
            "runs": [{ "workflow": "Deploy", "status": "completed", "conclusion": "failure", "url": "r" }] });
        let got = ship_items(&t);
        assert_eq!(
            got.iter().map(|i| i.words.as_str()).collect::<Vec<_>>(),
            ["Deploy failed", "Checks are running, 5 of 8 passed", "Merged"]
        );
    }

    #[test]
    fn a_pull_request_is_ready_only_with_nothing_in_its_way() {
        let stand = |p: Value| ship_items(&json!({ "pr": p }))[0].stand;
        assert_eq!(stand(pr(1, "OPEN", 3, 0, 0)), Stand::Ready);
        let with = |k: &str, v: Value| {
            let mut p = pr(1, "OPEN", 3, 0, 0);
            p[k] = v;
            stand(p)
        };
        assert_eq!(with("conflict", json!(true)), Stand::Conflict);
        assert_eq!(with("draft", json!(true)), Stand::Open);
        assert_eq!(with("review", json!("REVIEW_REQUIRED")), Stand::Open);
        assert_eq!(with("review", json!("CHANGES_REQUESTED")), Stand::Open);
    }

    #[test]
    fn ship_it_is_offered_for_new_work_only() {
        assert!(!can_ship(&json!({})));
        assert!(can_ship(&json!({ "toShip": { "ahead": 1, "dirty": 0 } })));
        assert!(!can_ship(&json!({ "toShip": { "ahead": 1 }, "pr": pr(1, "OPEN", 1, 0, 0) })));
        assert!(can_ship(&json!({ "toShip": { "ahead": 1 }, "pr": pr(1, "MERGED", 1, 0, 0) })), "work after a merge can go out too");
    }

    #[test]
    fn a_file_shows_its_rows_once_open_and_says_what_it_holds_back() {
        let mut p = Panel::default();
        let f = |path: &str, held: bool| json!({ "path": path, "add": 1, "del": 0, "held": held, "rows": if held { json!([]) } else { json!([{ "op": "+", "text": "\tx" }, { "op": "…", "count": 9 }]) } });
        p.files_came(&json!({ "body": { "kind": "inline", "files": [f("a", false), f("b", true)] } }));
        assert_eq!(p.at, [At::Head(0), At::Row(0, 0), At::Row(0, 1), At::Gap, At::Head(1)]);
        let rows = &p.files.as_ref().unwrap()[0].rows;
        assert_eq!((rows[0].text.as_str(), rows[1].text.as_str()), ("    x", "9 lines the same"));
        p.open.insert("b".to_owned());
        p.file_came(&json!({ "body": { "files": [f("b", false)] } }));
        assert_eq!(p.at.len(), 8, "b's rows came");
        p.files_came(&Value::Null);
        assert_eq!(p.none, "This folder isn't a git repository.");
    }
}
