//! The crew: what each member is doing, in the words a person would use. Their jobs are ordinary tasks.

use serde_json::{Value, json};
use wisp_view::model::s;
use wisp_view::sections::Section;

use crate::link::For;
use crate::member::all;
use crate::state::App;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Doing {
    Asks,
    Works,
    Done,
    Free,
    Paused,
}

/// The wisp names a member that reviews or checks by its id.
fn by_name(x: &str, crew: &[Value]) -> String {
    let mut out = x.to_owned();
    for m in crew {
        let (id, name) = (s(m, "id"), s(m, "name"));
        if id.len() >= 8 && !name.is_empty() && out.contains(id) {
            out = out.replace(id, name);
        }
    }
    out
}

/// A member's page's form: everything you can change about them.
impl App {
    /// The crew member whose job this task is.
    pub fn doer(&self, t: &Value) -> Option<&Value> {
        self.member(t.pointer("/ext/wisp.crew/id").and_then(Value::as_str)?)
    }

    pub fn member(&self, id: &str) -> Option<&Value> {
        self.crew.iter().find(|m| s(m, "id") == id)
    }

    /// What was said for a machine, said for a person, with the crew under their names.
    #[must_use]
    pub fn plainly(&self, x: &str) -> String {
        by_name(&crate::plain::plain(x), &self.crew)
    }

    /// Their tasks that aren't put away, what asks you first.
    pub fn jobs(&self, id: &str) -> Vec<(&String, &Value)> {
        let mut v: Vec<(&String, &Value)> = self
            .tasks
            .rows
            .iter()
            .filter(|(_, t)| of(t) == id)
            .filter(|(_, t)| !matches!(Section::of(t), Section::Done | Section::Archived | Section::Later))
            .collect();
        v.sort_by_key(|(_, t)| (rank(t), std::cmp::Reverse(wisp_view::model::updated(t))));
        v
    }

    /// What they're at, the task it's about, and it in a line.
    pub fn doing<'a>(&'a self, m: &'a Value) -> (Doing, Option<&'a String>, String) {
        if let Some((id, t)) = self.jobs(s(m, "id")).first() {
            let line = |k: &str| crate::ui::home::first_line(s(t, k));
            return match rank(t) {
                Doing::Asks => (Doing::Asks, Some(id), crate::ui::home::asks(t)),
                Doing::Works => (Doing::Works, Some(id), if line("live").is_empty() { "Starting".to_owned() } else { line("live") }),
                d => {
                    let said = if line("preview").is_empty() { s(t, "title").to_owned() } else { line("preview") };
                    (d, Some(id), format!("{}, {}", said.trim_end_matches('.'), crate::ui::ago(wisp_view::model::updated(t))))
                }
            };
        }
        if m.get("paused") == Some(&Value::Bool(true)) {
            return (Doing::Paused, None, "Paused".to_owned());
        }
        let last = m.get("log").and_then(Value::as_array).and_then(|l| l.iter().max_by_key(|x| x.get("at").and_then(Value::as_i64)));
        let said = last.map_or_else(
            || "No jobs yet".to_owned(),
            |x| format!("{}, {}", log_line(x).trim_end_matches('.'), crate::ui::ago(x.get("at").and_then(Value::as_i64).unwrap_or(0))),
        );
        (Doing::Free, None, said)
    }

    /// The sidebar with only this member's tasks, and back.
    pub fn only_member(&mut self, id: &str) {
        self.nav.only = (self.nav.only.as_deref() != Some(id)).then(|| id.to_owned());
        (self.nav.card, self.nav.want) = (None, None);
        self.arrange();
    }

    /// The pointer came to a face or to its card, or left it: the way from one to the other isn't leaving.
    pub fn point_at(&mut self, id: Option<&str>) {
        let wait = if self.nav.card.is_some() && id.is_some() { 90 } else { 180 };
        self.nav.want = Some((id.map(str::to_owned), crate::sys::Instant::now() + std::time::Duration::from_millis(wait)));
        self.link.wake_ms(wait + 5);
    }

    pub fn card_due(&mut self) -> bool {
        let Some((id, _)) = self.nav.want.take_if(|(_, at)| *at <= crate::sys::Instant::now()) else { return false };
        let moved = self.nav.card != id;
        self.nav.card = id;
        moved
    }

    /// The faces on the sidebar's Crew line, `fit` of them: who's at work or waits for you first, then the others as they
    /// stand. The one whose tasks alone are listed is always there, and picking them moves nobody.
    pub fn faces(&self, fit: usize) -> Vec<(&Value, Doing)> {
        let mut all: Vec<_> = self.crew.iter().map(|m| (m, self.doing(m).0)).collect();
        all.sort_by_key(|x| x.1.min(Doing::Done));
        if let Some(i) = all.iter().position(|x| self.nav.only.as_deref() == Some(s(x.0, "id"))).filter(|i| *i >= fit && fit > 0) {
            all.swap(i, fit - 1);
        }
        all.truncate(fit);
        all
    }

    pub fn pause_member(&mut self, id: &str) {
        let on = self.member(id).is_some_and(|m| m.get("paused") == Some(&Value::Bool(true)));
        if let Some(m) = self.crew.iter_mut().find(|m| s(m, "id") == id).and_then(Value::as_object_mut) {
            m.insert("paused".to_owned(), json!(!on));
        }
        self.link.cmd("crew.update", json!({ "id": id, "paused": !on }), For::CrewMoved);
    }
}

/// "Docs'" and "Scout's".
#[must_use]
pub fn whose(name: &str) -> String {
    format!("{name}{}", if name.ends_with('s') { "'" } else { "'s" })
}

/// The member whose job this is, or "".
#[must_use]
pub fn of(t: &Value) -> &str {
    ["/ext/wisp.crew/id", "/crew/id"].iter().find_map(|k| t.pointer(k).and_then(Value::as_str)).unwrap_or_default()
}

fn rank(t: &Value) -> Doing {
    match s(t, "state") {
        "waiting" | "asking" | "error" => Doing::Asks,
        "running" | "starting" | "queued" => Doing::Works,
        _ => Doing::Done,
    }
}

#[must_use]
pub fn log_line(x: &Value) -> String {
    let sum = crate::ui::home::first_line(s(x, "summary"));
    if sum.is_empty() { s(x, "title").to_owned() } else { sum }
}

/// When their work starts, from their schedule and what wakes them.
pub fn starts(m: &Value) -> String {
    let cron = s(m, "cron");
    if !cron.is_empty() {
        return cron_said(cron);
    }
    let on: Vec<&str> = m.get("on").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    if on.is_empty() { "Only when asked".to_owned() } else { format!("On {}", on.join(", ")) }
}

/// The usual schedules in words; any other as it's written.
#[must_use]
pub fn cron_said(c: &str) -> String {
    const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    let p: Vec<&str> = c.split_whitespace().collect();
    let num = |x: &str| x.parse::<u32>().ok();
    let clock = crate::clock::hour;
    let [m, h, dom, mon, dow] = p[..] else { return c.to_owned() };
    match (num(m), num(h), dom, mon, dow) {
        (Some(m), Some(h), "*", "*", "*") => format!("Every day at {}", clock(h, m)),
        (Some(m), Some(h), "*", "*", "1-5") => format!("Every weekday at {}", clock(h, m)),
        (Some(m), Some(h), "*", "*", d) if num(d).is_some_and(|d| d < 8) => {
            format!("Every {} at {}", DAYS[num(d).unwrap_or(0) as usize % 7], clock(h, m))
        }
        (Some(0), None, "*", "*", "*") if h == "*" => "Every hour".to_owned(),
        (Some(0), None, "*", "*", "*") if h.strip_prefix("*/").and_then(num).is_some() => format!("Every {} hours", &h[2..]),
        (None, None, "*", "*", "*") if h == "*" && m.starts_with("*/") => format!("Every {} minutes", &m[2..]),
        _ => c.to_owned(),
    }
}

impl App {
    /// Who gives work to whom: the hand-offs on each member's page, and those started by another's report.
    #[must_use]
    pub fn hand_overs(&self) -> Vec<(String, String)> {
        let mut out = self.hands.clone();
        for m in &self.crew {
            for to in all(m, "team") {
                let e = (s(m, "id").to_owned(), s(to, "crew").to_owned());
                if self.member(&e.1).is_some() && !out.contains(&e) {
                    out.push(e);
                }
            }
        }
        out
    }
}

/// The map's columns: who gets work goes to the right of who gives it. Members in no hand-over are left out of it.
#[must_use]
pub fn map(edges: &[(String, String)]) -> Vec<(String, usize, usize)> {
    let mut ids: Vec<&String> = Vec::new();
    for (a, b) in edges {
        for x in [a, b] {
            if !ids.contains(&x) {
                ids.push(x);
            }
        }
    }
    let mut depth: Vec<usize> = vec![0; ids.len()];
    let at = |x: &String| ids.iter().position(|y| *y == x).unwrap_or(0);
    // the hand-over that closes a loop doesn't push anyone right
    let mut on: Vec<(usize, usize)> = Vec::new();
    for (a, b) in edges {
        let (a, b) = (at(a), at(b));
        let mut seen = vec![b];
        let mut i = 0;
        while i < seen.len() {
            seen.extend(on.iter().filter(|e| e.0 == seen[i] && !seen.contains(&e.1)).map(|e| e.1).collect::<Vec<_>>());
            i += 1;
        }
        if !seen.contains(&a) {
            on.push((a, b));
        }
    }
    // as many passes as there are members settle any chain
    for _ in 0..ids.len() {
        for &(a, b) in &on {
            let want = depth[a] + 1;
            if depth[b] < want {
                depth[b] = want;
            }
        }
    }
    // one chain a row: a member goes on its giver's row when that place is free
    let mut out: Vec<(String, usize, usize)> = Vec::new();
    let mut order: Vec<usize> = (0..ids.len()).collect();
    order.sort_by_key(|i| depth[*i]);
    for i in order {
        let from = edges.iter().find(|(_, b)| b == ids[i]).and_then(|(a, _)| out.iter().find(|x| x.0 == *a)).map(|x| x.2);
        let free = |r: usize| !out.iter().any(|x| x.1 == depth[i] && x.2 == r);
        let start = from.unwrap_or(0);
        let row = (start..=start + ids.len()).find(|r| free(*r)).unwrap_or(start);
        out.push((ids[i].clone(), depth[i], row));
    }
    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{by_name, cron_said, map};

    #[test]
    fn a_member_is_said_by_name() {
        let crew = [json!({ "id": "0bd4f9654d013a3a", "name": "Scout" }), json!({ "id": "", "name": "No one" })];
        assert_eq!(by_name("0bd4f9654d013a3a gave no clear yes or no", &crew), "Scout gave no clear yes or no");
        assert_eq!(by_name("nothing here", &crew), "nothing here");
    }

    #[test]
    fn a_schedule_is_said_in_words() {
        assert_eq!(cron_said("0 2 * * *"), "Every day at 2:00");
        assert_eq!(cron_said("0 9 * * 1"), "Every Monday at 9:00");
        assert_eq!(cron_said("30 8 * * 1-5"), "Every weekday at 8:30");
        assert_eq!(cron_said("*/30 * * * *"), "Every 30 minutes");
        assert_eq!(cron_said("0 * * * *"), "Every hour");
        assert_eq!(cron_said("0 */2 * * *"), "Every 2 hours");
        assert_eq!(cron_said("5 4 1 * *"), "5 4 1 * *");
    }

    #[test]
    fn the_map_reads_left_to_right_one_chain_a_row() {
        let e = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        let m = map(&[e("nightly", "reviewer"), e("reviewer", "fixer"), e("release", "docs")]);
        let at = |id: &str| m.iter().find(|x| x.0 == id).map(|x| (x.1, x.2)).unwrap();
        assert_eq!([at("nightly"), at("reviewer"), at("fixer")], [(0, 0), (1, 0), (2, 0)]);
        assert_eq!([at("release"), at("docs")], [(0, 1), (1, 1)]);
        assert_eq!(
            map(&[e("a", "b"), e("b", "a")]),
            [("a".into(), 0, 0), ("b".into(), 1, 0)],
            "a loop is still drawn, from its first giver"
        );
    }

    #[test]
    fn a_face_leaves_only_their_tasks_in_the_list() {
        use crate::state::{App, Side};
        let mut a = App::with(crate::link::Link::offline());
        a.crew = ["Ada", "Bo", "Cy"].iter().map(|n| json!({ "id": n.to_lowercase(), "name": n })).collect();
        let job = |of: &str| json!({ "title": "A job", "state": "review", "cwd": "/w", "crew": { "id": of }, "updatedAt": 1 });
        for (id, of) in [("t1", "ada"), ("t2", "bo"), ("t3", "")] {
            a.tasks.rows.insert(id.to_owned(), job(of));
        }
        a.loaded = true;
        a.arrange();
        let listed = |a: &App| a.side.iter().filter(|x| matches!(x, Side::Task(_))).count();
        assert_eq!(listed(&a), 3);
        a.only_member("bo");
        assert_eq!(listed(&a), 1);
        // the one picked is there even where few fit, and the first stays where it was
        a.only_member("cy");
        assert_eq!(listed(&a), 0);
        let shown: Vec<_> = a.faces(2).iter().map(|x| wisp_view::model::s(x.0, "id").to_owned()).collect();
        assert_eq!(shown, ["ada", "cy"]);
        // they leave the crew: everyone's tasks are back
        a.crew.truncate(2);
        a.arrange();
        assert_eq!((listed(&a), a.nav.only.is_none()), (3, true));
        assert_eq!([super::whose("Docs"), super::whose("Bo")], ["Docs'", "Bo's"]);
    }
}
