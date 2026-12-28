//! A run of a workflow looked into: why each step went as it did, how long it waited and worked, what it was asked and
//! what it gave. The same reads as `wisp workflows why`, `inspect` and `timeline`.

use serde_json::{Value, json};
use wisp_view::model::{s, updated};

use crate::review::took;
use crate::state::{App, Page};

/// What came for the run on the page.
#[derive(Debug, Default, Clone)]
pub struct Trace {
    /// its task and the run, and when that task last moved as this was read
    pub of: (String, String),
    pub at: i64,
    pub why: Option<Value>,
    pub steps: Option<Value>,
    pub time: Option<Value>,
    pub bad: String,
}

/// "try[way=fast]" as "try, fast".
#[must_use]
pub fn node(id: &str) -> String {
    let Some((step, with)) = id.strip_suffix(']').and_then(|x| x.split_once('[')) else { return id.to_owned() };
    let each: Vec<&str> = with.split(", ").map(|x| x.split_once('=').map_or(x, |x| x.1)).collect();
    format!("{step}, {}", each.join(", "))
}

/// A value as words: nothing for an empty one, the text of an answer, else what it holds.
#[must_use]
pub fn brief(v: &Value) -> String {
    match v {
        Value::Null => "nothing".to_owned(),
        Value::String(x) if x.trim().is_empty() => "nothing".to_owned(),
        Value::String(x) => x.trim().to_owned(),
        Value::Array(a) if a.is_empty() => "nothing".to_owned(),
        Value::Object(o) => match o.get("text").or_else(|| o.get("summary")).and_then(Value::as_str).filter(|t| !t.trim().is_empty()) {
            Some(t) => t.trim().to_owned(),
            None => serde_json::to_string_pretty(v).unwrap_or_default(),
        },
        _ => v.to_string(),
    }
}

/// What the step read to be asked what it was: "matrix.way: fast".
#[must_use]
pub fn reads(step: &Value) -> Vec<String> {
    let of = |v: &Value, k: &str| v.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut out: Vec<String> = Vec::new();
    for r in of(step, "tries").iter().flat_map(|t| of(t, "reads")) {
        let none = of(&r, "paths").iter().find_map(|p| p.get("empty").and_then(Value::as_str).map(str::to_owned));
        let line = format!("{}: {}{}", s(&r, "expr"), brief(&r["value"]), none.map_or_else(String::new, |w| format!(" ({w})")));
        if !out.contains(&line) {
            out.push(line);
        }
    }
    out
}

/// What made the run as long as it was.
#[must_use]
pub fn slow(v: &Value) -> Option<String> {
    let steps = v.get("steps")?.as_array()?;
    let one = |k: &str| steps.iter().find(|x| s(x, "id") == s(v, k));
    let ms = |x: Option<&Value>, k: &str| x.and_then(|x| x.get(k)).and_then(Value::as_i64).unwrap_or(0);
    let (waited, long) = (one("waitedLongest"), one("slowest"));
    let (wait, work) = (ms(waited, "waitMs"), ms(long, "workMs"));
    if wait > work && wait >= 1000 {
        return waited.map(|x| {
            format!("{} waited {} for its turn, then worked {}.", node(s(x, "id")), took(wait), took(ms(waited, "workMs").max(1000)))
        });
    }
    let total = v.get("totalMs").and_then(Value::as_i64).unwrap_or(0);
    long.filter(|_| work >= 1000 && steps.len() > 1)
        .map(|x| format!("{} took longest: {} of {}.", node(s(x, "id")), took(work), took(total.max(work))))
}

/// A step's bar on the run's own time: where it was ready, how long it waited, how long it worked, each from 0 to 1.
#[must_use]
#[allow(clippy::cast_precision_loss)] // times on the screen
pub fn bar(v: &Value, step: &Value, now: i64) -> (f32, f32, f32) {
    let n = |v: &Value, k: &str| v.get(k).and_then(Value::as_i64);
    let start = n(v, "startedAt").unwrap_or(0);
    let end = n(v, "endedAt").unwrap_or(now).max(start + 1);
    let of = |ms: i64| (ms as f32 / (end - start) as f32).clamp(0.0, 1.0);
    let ready = of(n(step, "readyAt").unwrap_or(start) - start);
    if n(step, "startedAt").is_none() {
        return (ready, 0.0, 0.0);
    }
    let wait = of(n(step, "waitMs").unwrap_or(0)).min(1.0 - ready);
    let work = of(n(step, "workMs").unwrap_or(0)).min(1.0 - ready - wait);
    (ready, wait, work)
}

impl App {
    /// The run this page is about, as its task's row tells it.
    #[must_use]
    pub fn run_row(&self, task: &str, run: &str) -> Option<&Value> {
        self.task(task)?.get("workflowRuns")?.as_array()?.iter().find(|r| s(r, "id") == run)
    }

    /// Reads the trace of the run on the page, again when its task moved.
    pub fn read_trace(&mut self) {
        let Page::Trace(task, run) = self.page.clone() else { return };
        let at = self.task(&task).map_or(0, updated);
        let of = (task.clone(), run.clone());
        if self.trace.of == of && self.trace.at == at {
            return;
        }
        if self.trace.of == of {
            self.trace.at = at;
        } else {
            self.trace = Trace { of: of.clone(), at, ..Trace::default() };
        }
        for (i, cmd) in ["workflows.why", "workflows.inspect", "workflows.timeline"].into_iter().enumerate() {
            let of = of.clone();
            self.then(&task, cmd, json!({ "id": run }), move |me, r| {
                if me.trace.of != of {
                    return;
                }
                match (r, i) {
                    (Ok(v), 0) => me.trace.why = Some(v),
                    (Ok(v), 1) => me.trace.steps = Some(v),
                    (Ok(v), _) => me.trace.time = Some(v),
                    (Err(e), _) => me.trace.bad = e,
                }
            });
        }
    }

    /// The same run again from this step on: what came before it is kept.
    pub fn run_from(&mut self, step: &str) {
        let Page::Trace(task, run) = self.page.clone() else { return };
        self.say("Starting it again".to_owned());
        self.then(&task, "workflows.rerun", json!({ "id": run, "from": step }), |me, r| match r {
            Ok(v) => me.go(Page::Task(s(&v, "id").to_owned())),
            Err(e) => me.say(e),
        });
    }

    /// An agent reads the run and says what to change; it changes nothing by itself.
    pub fn ask_about_run(&mut self) {
        let Page::Trace(task, run) = self.page.clone() else { return };
        let row = self.run_row(&task, &run);
        let name = row.map_or("", crate::ui::runs::run_name).to_owned();
        let went_wrong = row.is_some_and(|r| !matches!(s(r, "state"), "done" | "running"));
        let t = self.task(&task);
        let prompt = [
                if went_wrong { format!("Look into what went wrong in {name}.") } else { format!("Look into how {name} went.") },
                format!("It is the workflow run {run}: wisp's tools read it (workflows_why first; or `wisp workflows why {run}`)."),
                if went_wrong {
                    "Tell me in plain words what went wrong and why, then propose the smallest change to the workflow (or to what it runs) that fixes it, as a diff.".to_owned()
                } else {
                    "Tell me in plain words what each step gave and what took longest, then propose the smallest change that would make it faster or better, as a diff.".to_owned()
                },
                "Don't apply it or rerun anything until I say so.".to_owned(),
        ].join("\n");
        let mut a = json!({
            "title": format!("What happened in {name}"),
            "prompt": prompt,
        });
        for k in ["cwd", "agent"] {
            if let Some(x) = t.map(|t| s(t, k)).filter(|x| !x.is_empty()) {
                a[k] = json!(x);
            }
        }
        self.say("Asking an agent to read it".to_owned());
        self.then(&task, "runtime.create", a, |me, r| match r {
            Ok(v) => me.go(Page::Task(s(&v, "id").to_owned())),
            Err(e) => me.say(e),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_is_named_as_people_say_it() {
        assert_eq!(node("try[way=fast]"), "try, fast");
        assert_eq!(node("plan"), "plan");
    }

    #[test]
    fn what_a_step_gave_is_its_words() {
        assert_eq!(brief(&json!({ "text": "All done.", "title": "x" })), "All done.");
        assert_eq!(brief(&json!([])), "nothing");
        assert_eq!(brief(&json!(["a"])), "[\"a\"]");
        let step = json!({ "tries": [{ "reads": [{ "expr": "matrix.way", "value": "fast" }] }, { "reads": [{ "expr": "matrix.way", "value": "fast" }] }] });
        assert_eq!(reads(&step), ["matrix.way: fast"]);
    }

    #[test]
    fn a_bar_stands_where_its_step_ran_and_never_leaves_the_track() {
        let v = json!({ "startedAt": 1000, "endedAt": 2000 });
        assert_eq!(bar(&v, &json!({ "readyAt": 1500, "startedAt": 1600, "waitMs": 100, "workMs": 400 }), 0), (0.5, 0.1, 0.4));
        assert_eq!(bar(&v, &json!({ "readyAt": 1500 }), 0), (0.5, 0.0, 0.0));
        let (a, b, c) = bar(&v, &json!({ "readyAt": 1500, "startedAt": 1500, "waitMs": 900, "workMs": 900 }), 0);
        assert!(a + b + c <= 1.0);
    }

    #[test]
    fn the_long_part_is_told() {
        let steps = json!([{ "id": "a", "waitMs": 0, "workMs": 60_000 }, { "id": "b[way=x]", "waitMs": 90_000, "workMs": 5_000 }]);
        let v = json!({ "steps": steps, "slowest": "a", "waitedLongest": "b[way=x]", "totalMs": 100_000 });
        assert_eq!(slow(&v).unwrap(), "b, x waited 1m 30s for its turn, then worked 5s.");
        let v = json!({ "steps": steps, "slowest": "a", "totalMs": 100_000 });
        assert_eq!(slow(&v).unwrap(), "a took longest: 1m 0s of 1m 40s.");
    }
}
