//! What agents did in a repo, kept in the repo: a task saved into its `.wisp/`, the list of them, one read whole, and
//! who changed a file, a pull request or a commit.

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::find::{Hit, To};
use crate::link::{For, Then};
use crate::state::{App, Page};

/// At most this many projects are asked who changed something: each is a `git blame`.
const ASKED: usize = 8;

/// Where a task's save stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kept {
    /// the wisp would save it: your repo keeps the others
    Offered,
    /// how many files, not pushed yet
    Saved(usize),
    /// to a branch; its pull request, or where to open one
    Pushed(String, Option<String>, Option<String>),
}

#[must_use]
pub fn kept(t: &Value) -> Option<Kept> {
    let x = t.pointer("/ext/wisp.history")?;
    let link = |v: &Value, k: &str| Some(s(v, k).to_owned()).filter(|u| !u.is_empty());
    if let Some(p) = x.get("pushed").filter(|p| p.is_object()) {
        return Some(Kept::Pushed(s(p, "branch").to_owned(), link(p, "pr"), link(p, "compare")));
    }
    if let Some(f) = x.pointer("/tracked/files").and_then(Value::as_array) {
        return Some(Kept::Saved(f.len()));
    }
    (x.get("offer") == Some(&Value::Bool(true))).then_some(Kept::Offered)
}

/// What a search names that a repo can say who made: a file or its lines, a pull request, a commit.
#[must_use]
pub fn target(q: &str) -> Option<String> {
    let w = q.trim();
    if w.is_empty() || w.contains(char::is_whitespace) {
        return None;
    }
    let digits = |x: &str| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit());
    if let Some(n) = w.strip_prefix('#').or_else(|| w.trim_end_matches('/').rsplit_once("/pull/").map(|x| x.1)) {
        return digits(n).then(|| format!("#{n}"));
    }
    if w.contains("://") {
        return None;
    }
    let hex = (7..=40).contains(&w.len()) && w.bytes().all(|b| b.is_ascii_hexdigit());
    if hex && w.bytes().any(|b| b.is_ascii_digit()) {
        return Some(w.to_lowercase());
    }
    let path = match w.rsplit_once(':') {
        Some((p, at)) if at.split('-').all(digits) => p,
        _ => w,
    };
    let ext = path
        .rsplit_once('.')
        .is_some_and(|(a, x)| !a.is_empty() && (1..=8).contains(&x.len()) && x.bytes().all(|b| b.is_ascii_alphanumeric()));
    (path.contains('/') || ext).then(|| w.to_owned())
}

/// What a task did to it, in a few words.
fn did(answer: &Value, card: &Value, q: &str) -> String {
    let lines = card.pointer("/what/lines").and_then(Value::as_u64).unwrap_or(0);
    match s(answer, "kind") {
        "pr" => format!("Opened {q}"),
        "lines" => format!("Wrote {}", q.rsplit_once(':').map_or("it".to_owned(), |x| format!("line {}", x.1))),
        "file" if lines == 1 => "Edited it, 1 line still there".to_owned(),
        "file" => format!("Edited it, {lines} lines still there"),
        "folder" => "Edited files here".to_owned(),
        _ => "Changed it".to_owned(),
    }
}

impl App {
    /// The folder of a project, where its saved tasks are.
    #[must_use]
    pub fn repo_of(&self, project: &str) -> String {
        self.tasks.projects.list.iter().find(|p| p.id == project).map_or_else(String::new, |p| p.path.clone())
    }

    pub fn save_in_repo(&mut self, id: &str) {
        self.say("Saving it in the repo".to_owned());
        self.then(id, "history.save", json!({ "id": id }), move |me, r| match r {
            Ok(v) => {
                let n = v.get("files").and_then(Value::as_array).map_or(0, Vec::len);
                let hid = v.get("scrubbed").and_then(Value::as_u64).unwrap_or(0);
                let hid = if hid > 0 { format!(". {hid} secrets and private paths left out") } else { String::new() };
                me.say(format!("Saved in .wisp, {}{hid}", crate::member::count(n, "file")));
            }
            Err(e) => me.refused(e),
        });
    }

    pub fn push_saved(&mut self, id: &str) {
        self.say("Pushing it".to_owned());
        self.then(id, "history.push", json!({ "id": id }), move |me, r| match r {
            Ok(v) => me.say(match (s(&v, "branch"), s(&v, "pr")) {
                ("", _) => "It was there already".to_owned(),
                (b, "") => format!("Pushed to {b}"),
                (b, _) => format!("Pushed to {b}, with a pull request"),
            }),
            Err(e) => me.refused(e),
        });
    }

    /// A project's saved tasks, by the words in the box: `src/auth/` is a folder, the rest are words.
    pub fn read_repo(&mut self, project: &str) {
        let q = self.repo_q.text.trim().to_owned();
        let mut a = json!({ "repo": self.repo_of(project) });
        if !q.is_empty() {
            let path = q.ends_with('/') || q.contains('/') && !q.contains(' ');
            a[if path { "path" } else { "grep" }] = json!(q);
        }
        self.read("repo", "history.list", a);
    }

    pub fn open_saved(&mut self, project: &str, id: &str) {
        self.go(Page::Saved(project.to_owned(), id.to_owned()));
    }

    /// A new task that goes on from a saved one, on today's code.
    pub fn go_on_from(&mut self, project: &str) {
        let v = self.got("report");
        let (t, words) = (v.get("task").unwrap_or(&Value::Null), s(v, "prompt"));
        let mut a = json!({
            "prompt": format!("Carry on from this earlier task, on today's code.\n\nIt was asked:\n{words}\n\nWhat happened:\n{}", s(v, "report")),
            "title": format!("{} (resumed)", s(t, "title")),
            "cwd": self.repo_of(project),
            "worktree": self.own_tree(project),
            "lineage": { "forkOf": s(t, "id") },
        });
        if self.agents.iter().any(|x| x.id == s(t, "agent")) {
            a["agent"] = json!(s(t, "agent"));
        }
        self.link.cmd("runtime.create", a, self.created());
    }

    /// Asks each project which tasks are behind what's typed, for the search.
    pub fn who_changed(&mut self, q: &str) {
        let Some(at) = target(q) else { return };
        let list: Vec<(String, String)> =
            self.tasks.projects.list.iter().filter(|p| !p.path.is_empty()).take(ASKED).map(|p| (p.id.clone(), p.path.clone())).collect();
        for (project, path) in list {
            let (typed, at2) = (q.to_owned(), at.clone());
            let came = Then::new(move |me: &mut Self, r: Result<Value, String>| {
                let Ok(v) = r else { return };
                let mut hits = Vec::new();
                for c in v.get("tasks").and_then(Value::as_array).into_iter().flatten() {
                    let id = s(c, "task").to_owned();
                    let to = if me.task(&id).is_some() {
                        To::Page(Page::Task(id.clone()))
                    } else {
                        To::Page(Page::Saved(project.clone(), id.clone()))
                    };
                    let title = if s(c, "title").is_empty() { id.chars().take(12).collect() } else { s(c, "title").to_owned() };
                    hits.push(Hit { to, title, under: format!("{}, {project}", did(&v, c, &at2)) });
                }
                me.also_found(&typed, hits);
            });
            self.link.cmd("history.blame", json!({ "repo": path, "target": at }), For::Then(came));
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Kept, kept, target};

    #[test]
    fn a_search_names_a_file_a_pull_request_or_a_commit() {
        for (q, is) in [
            ("#1539", Some("#1539")),
            ("https://github.com/a/b/pull/12/", Some("#12")),
            ("83f6e978", Some("83f6e978")),
            ("src/a.ts:42", Some("src/a.ts:42")),
            ("a.ts", Some("a.ts")),
            ("src/auth/", Some("src/auth/")),
            ("auth", None),
            ("fix the login", None),
            ("https://example.com/x", None),
            ("#topic", None),
        ] {
            assert_eq!(target(q).as_deref(), is, "{q}");
        }
    }

    #[test]
    fn a_task_is_offered_then_saved_then_pushed() {
        let of = |v: serde_json::Value| kept(&json!({ "ext": { "wisp.history": v } }));
        assert_eq!(of(json!({ "offer": false })), None);
        assert_eq!(of(json!({ "offer": true })), Some(Kept::Offered));
        assert_eq!(of(json!({ "tracked": { "files": ["a", "b"] } })), Some(Kept::Saved(2)));
        let p = of(json!({ "tracked": { "files": ["a"] }, "pushed": { "branch": "main", "pr": "u" } }));
        assert_eq!(p, Some(Kept::Pushed("main".into(), Some("u".into()), None)));
    }
}
