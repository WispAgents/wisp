//! Several agents on one job, compared: each run's numbers, and what can honestly be said about them.

use serde_json::{Value, json};
use wisp_view::model::{created, s};

use crate::link::For;
use crate::state::{App, Page};

/// A difference under this share says nothing about one run each.
const NEAR: f64 = 0.05;

/// One run's numbers over its turns; its files and tests are what the last turn left.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Run {
    pub agent: String,
    pub live: bool,
    pub ms: i64,
    pub cost: Option<f64>,
    pub tokens: u64,
    pub steps: u64,
    pub files: usize,
    pub add: usize,
    pub del: usize,
    /// passed and failed
    pub tests: Option<(u64, u64)>,
    pub asked: usize,
    pub unfinished: bool,
}

fn n(v: &Value, k: &str) -> u64 {
    v.get(k).and_then(Value::as_u64).unwrap_or(0)
}

#[must_use]
pub fn run(task: &Value, turns: &[Value]) -> Run {
    let live = matches!(s(task, "state"), "running" | "waiting");
    let mut r = Run { agent: s(task, "agent").to_owned(), live, ..Run::default() };
    for t in turns {
        let st = t.get("stats").unwrap_or(&Value::Null);
        let at = |k: &str| t.get(k).and_then(Value::as_i64);
        let told = ["durationMs", "ms"].iter().find_map(|k| st.get(*k).and_then(Value::as_i64)).filter(|m| *m > 0);
        r.ms += told.or_else(|| Some(at("endedAt")? - at("startedAt")?)).unwrap_or(0);
        if let Some(c) = st.get("costUsd").and_then(Value::as_f64) {
            r.cost = Some(r.cost.unwrap_or(0.0) + c);
        }
        r.tokens += n(st, "inputTokens") + n(st, "outputTokens");
        r.steps += n(t, "nEvents");
    }
    let Some(last) = turns.last() else { return r };
    r.asked = turns.iter().skip(1).filter(|t| !matches!(s(t, "by"), "wisp" | "compact")).count();
    r.unfinished = !live && matches!(s(last, "status"), "error" | "stopped");
    let changes = last.pointer("/ext/wisp.runtime/changes").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    for e in crate::edits::edited(changes) {
        r.files += 1;
        r.add += e.count('+');
        r.del += e.count('-');
    }
    let blocks = last.pointer("/presentation/blocks").and_then(Value::as_array).into_iter().flatten();
    for b in blocks.filter(|b| s(b, "type") == "tests") {
        let (p, f) = r.tests.unwrap_or_default();
        r.tests = Some((p + n(b, "passed"), f + n(b, "failed")));
    }
    r
}

/// "A", "B", …
#[must_use]
pub fn letter(i: usize) -> char {
    u8::try_from(i).map_or('?', |i| char::from(b'A' + i))
}

/// What the numbers say once every run has ended, against the first.
#[must_use]
pub fn verdict(runs: &[Run]) -> String {
    let Some((a, rest)) = runs.split_first() else { return String::new() };
    if runs.iter().any(|r| r.live) {
        return String::new();
    }
    let mut said: Vec<String> = Vec::new();
    for (i, b) in rest.iter().enumerate() {
        let name = letter(i + 1);
        let line = if a.unfinished || b.unfinished {
            let who = if a.unfinished && b.unfinished { "They".to_owned() } else { (if a.unfinished { 'A' } else { name }).to_string() };
            format!("{who} didn't finish, so there's nothing to compare.")
        } else if a.asked != b.asked {
            format!("{name} had more or fewer follow-ups, so it isn't the same work.")
        } else if a.agent != b.agent {
            "Different agents count tokens differently, so only time and cost compare.".to_owned()
        } else {
            against(a, b, name)
        };
        if !line.is_empty() && !said.contains(&line) {
            said.push(line);
        }
    }
    if let Some((p, 0)) = a.tests.filter(|t| t.0 > 0)
        && rest.iter().all(|r| r.tests == a.tests)
    {
        said.push(format!("Every run passed {p} tests."));
    }
    said.join(" ")
}

fn against(a: &Run, b: &Run, name: char) -> String {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let by = |a: f64, b: f64| (((b - a).abs() / a * 100.0).round() as u64).min(if b < a { 99 } else { u64::MAX });
    let far = |a: f64, b: f64| a > 0.0 && b > 0.0 && (b - a).abs() / a >= NEAR;
    let mut l = Vec::new();
    #[allow(clippy::cast_precision_loss)]
    let (ta, tb) = (a.tokens as f64, b.tokens as f64);
    if far(ta, tb) {
        l.push(format!("used {}% {} tokens", by(ta, tb), if tb < ta { "fewer" } else { "more" }));
    }
    if let (Some(x), Some(y)) = (a.cost, b.cost)
        && far(x, y)
    {
        l.push(format!("cost {}% {}", by(x, y), if y < x { "less" } else { "more" }));
    }
    if (b.ms - a.ms).abs() >= 5000 {
        l.push(format!("took {} {}", crate::review::took((b.ms - a.ms).abs()), if b.ms < a.ms { "less" } else { "longer" }));
    }
    match l.pop() {
        None => format!("{name} used about the same as A."),
        Some(last) if l.is_empty() => format!("{name} {last} than A."),
        Some(last) => format!("{name} {} and {last} than A.", l.join(", ")),
    }
}

/// What the second of two runs did differently, as the wisp says it.
#[must_use]
pub fn differs(task: &Value) -> Option<String> {
    let l = task.pointer("/trial/differs").and_then(Value::as_array)?;
    let one = |d: &Value| {
        let v: Vec<String> = d
            .get("values")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|x| if x.is_empty() { "its own model".to_owned() } else { x.to_owned() })
            .collect();
        let name = if s(d, "key") == "subagentModel" { "Helpers" } else { "Skills" };
        format!("{name}: {}", v.join(", then "))
    };
    (!l.is_empty()).then(|| l.iter().map(one).collect::<Vec<_>>().join(". "))
}

impl App {
    /// From runs side by side back to the task you came from, when it's one of them.
    pub fn leave_versus(&mut self) -> bool {
        if let Page::Trace(task, _) = self.page.clone() {
            self.go(Page::Task(task));
            return true;
        }
        let Page::Versus(group) = self.page.clone() else { return false };
        let runs = self.runs_of(&group);
        let to = runs.iter().map(|t| s(t, "id")).find(|id| self.before.as_deref() == Some(id)).map(str::to_owned);
        to.is_some_and(|id| {
            self.go(Page::Task(id));
            true
        })
    }

    /// The runs of one job, first started first; two ways in their own order.
    #[must_use]
    pub fn runs_of(&self, group: &str) -> Vec<&Value> {
        let live = |t: &&Value| !wisp_view::sections::truthy(t, "archived");
        let mut l: Vec<&Value> = self.tasks.rows.values().filter(|t| !group.is_empty() && s(t, "groupId") == group).filter(live).collect();
        l.sort_by_key(|t| (t.pointer("/trial/run").and_then(Value::as_u64).unwrap_or(0), created(t)));
        l
    }

    /// Asks for the turns of the runs on the page, again when one moved.
    pub fn read_runs(&mut self) {
        let Page::Versus(group) = &self.page else { return };
        let ids: Vec<(String, i64)> = self.runs_of(group).iter().map(|t| (s(t, "id").to_owned(), wisp_view::model::updated(t))).collect();
        for (id, at) in ids {
            if self.past.versus.insert(id.clone(), at) != Some(at) {
                self.read(&format!("run:{id}"), "runtime.turns", json!({ "id": id }));
                self.read_run_changes(&id, None);
            }
        }
    }

    /// What a run changed since it left its base; only this file of it, whole, when one is named.
    fn read_run_changes(&mut self, id: &str, only: Option<String>) {
        let me = id.to_owned();
        self.then(id, "runtime.get", json!({ "id": id }), move |s, r| {
            let tree = r.as_ref().ok().and_then(|v| v.pointer("/ext/wisp.worktrees")).cloned().unwrap_or_default();
            let at = |k: &str| wisp_view::model::s(&tree, k).to_owned();
            let (path, base) = (at("path"), at("baseRef"));
            if path.is_empty() {
                let why = "It worked in the project's own folder, so its changes can't be told apart".to_owned();
                s.past.changed.insert(me, Err(why));
                return;
            }
            let mut args = json!({ "path": path, "base": if base.is_empty() { "HEAD" } else { &base }, "inline": true });
            match &only {
                Some(p) => args["only"] = json!([p]),
                None => args["rowsMax"] = json!(crate::panel::ROWS),
            }
            let id = me.clone();
            s.then(&id, "git.changes", args, move |s, r| match (r, only) {
                (Ok(v), None) => drop(s.past.changed.insert(me, Ok(crate::panel::diffs(&v)))),
                (Ok(v), Some(_)) => {
                    let Some(Ok(files)) = s.past.changed.get_mut(&me) else { return };
                    for new in crate::panel::diffs(&v) {
                        if let Some(f) = files.iter_mut().find(|f| f.d.path == new.d.path) {
                            *f = new;
                        }
                    }
                }
                (Err(_), None) => drop(s.past.changed.insert(me, Err("Its copy of the project is gone".to_owned()))),
                (Err(e), Some(_)) => s.say(e),
            });
        });
    }

    /// Opens a file in every run's column, or folds it.
    pub fn open_side(&mut self, path: &str) {
        let key = (format!("side:{path}"), 0);
        self.toggle_open(&key);
        if !self.opened.contains(&key) {
            return;
        }
        let held = |f: &Result<Vec<crate::panel::File>, String>| f.as_ref().is_ok_and(|l| l.iter().any(|f| f.d.path == path && f.d.held));
        let ids: Vec<String> = self.past.changed.iter().filter(|(_, f)| held(f)).map(|(id, _)| id.clone()).collect();
        for id in ids {
            self.read_run_changes(&id, Some(path.to_owned()));
        }
    }

    /// Keeps one run and puts the others away, their copies of the project with them.
    pub fn keep_run(&mut self, id: &str) {
        let Some(group) = self.task(id).map(|t| s(t, "groupId").to_owned()) else { return };
        let others: Vec<(String, bool)> = self
            .runs_of(&group)
            .iter()
            .filter(|t| s(t, "id") != id)
            .map(|t| (s(t, "id").to_owned(), matches!(s(t, "state"), "running" | "waiting")))
            .collect();
        let trial = self.task(id).is_some_and(|t| t.get("trial").is_some_and(Value::is_object));
        let keep = id.to_owned();
        let note = if others.len() == 1 {
            "The other run is archived, and its copy of the project is deleted with what it changed."
        } else {
            "The other runs are archived, and their copies of the project are deleted with what they changed."
        };
        self.sure("Keep this one?", note, "Keep it", move |a| {
            for (o, live) in &others {
                if *live {
                    a.on(o).cmd("runtime.stop", json!({ "id": o }), For::Other);
                }
                if !trial {
                    a.on(o).cmd("runtime.archive", json!({ "id": o, "archived": true }), For::Other);
                }
            }
            if trial {
                a.on(&keep).cmd("runtime.trial.keep", json!({ "id": keep }), For::Other);
            }
            let ids: Vec<&String> = others.iter().map(|o| &o.0).collect();
            a.on(&keep).cmd("worktrees.clean", json!({ "ids": ids, "force": true }), For::Other);
            a.go(Page::Task(keep.clone()));
            a.say("Kept. The others are archived".to_owned());
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{Run, differs, run, verdict};
    use serde_json::json;

    #[test]
    fn a_runs_numbers_add_up_over_its_turns() {
        let task = json!({ "agent": "claude", "state": "review" });
        let turns = [
            json!({ "startedAt": 0, "endedAt": 9000, "nEvents": 4, "stats": { "ms": 8000, "costUsd": 0.5, "inputTokens": 100, "outputTokens": 20 } }),
            json!({ "startedAt": 0, "endedAt": 2000, "nEvents": 1, "by": "user", "status": "done", "stats": { "costUsd": 0.25 },
                "presentation": { "blocks": [{ "type": "tests", "passed": 4, "failed": 1 }, { "type": "tests", "passed": 2 }] },
                "ext": { "wisp.runtime": { "changes": [{ "file": "a.txt", "op": "add", "edits": [{ "before": "", "after": "x\ny\n" }] }] } } }),
        ];
        let r = run(&task, &turns);
        assert_eq!((r.ms, r.cost, r.tokens, r.steps, r.asked), (10_000, Some(0.75), 120, 5, 1));
        assert_eq!((r.files, r.add, r.del, r.tests, r.live), (1, 2, 0, Some((6, 1)), false));
    }

    #[test]
    fn only_what_the_numbers_say_is_said() {
        let a = Run { agent: "claude".into(), ms: 100_000, cost: Some(1.0), tokens: 1000, tests: Some((3, 0)), ..Run::default() };
        let b = Run { ms: 40_000, cost: Some(0.5), tokens: 1010, ..a.clone() };
        assert_eq!(verdict(&[a.clone(), b.clone()]), "B cost 50% less and took 1m 0s less than A. Every run passed 3 tests.");
        assert_eq!(verdict(&[a.clone(), Run { live: true, ..b.clone() }]), "");
        assert!(verdict(&[a.clone(), Run { agent: "codex".into(), ..b.clone() }]).starts_with("Different agents"));
        assert!(verdict(&[a.clone(), Run { unfinished: true, ..b }]).starts_with("B didn't finish"));
        assert_eq!(verdict(&[a.clone(), Run { tests: None, ..a }]), "B used about the same as A.");
    }

    #[test]
    fn a_trial_says_its_one_difference() {
        let t = json!({ "trial": { "differs": [{ "key": "subagentModel", "values": ["", "haiku"] }] } });
        assert_eq!(differs(&t).as_deref(), Some("Helpers: its own model, then haiku"));
        assert_eq!(differs(&json!({})), None);
    }
}
