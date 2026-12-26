//! The sidebar's sections and projects, by the GUI's rules (shell-list `model/sections.ts`, shell `rows-view.ts`): a list
//! row flattened as the GUI reads it, the section it sits in, and the project it belongs to.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};
use wisp_protocol::{Change, EntityOp, Row};

use crate::model::s;

/// Setting key keeping your manual task order across active sections (`Needs you`, `Working`, `Scheduled`, `For later`).
pub const TASK_ORDER: &str = "runtime.taskOrder";

/// A list row as the GUI's list reads it (shell-list `flatSession`): the body, the summary over it, then the row's own
/// columns (camelCase) over both, so a column patched since (`/state`, `/unread`) is never hidden by a stale summary;
/// and what wisp.later has scheduled on it (`ext."wisp.later".later`, soonest first) as `later`, which Scheduled reads.
pub fn list_row(v: &Value) -> Value {
    let mut out = Map::new();
    for part in ["body", "summary"] {
        if let Some(b) = v.get(part).and_then(Value::as_object) {
            out.extend(b.iter().map(|(k, x)| (k.clone(), x.clone())));
        }
    }
    if let Some(o) = v.as_object() {
        for (k, x) in o.iter().filter(|(k, x)| *k != "body" && *k != "summary" && !x.is_null()) {
            out.insert(camel(k), x.clone());
        }
    }
    if !out.contains_key("later")
        && let Some(items) = out.get("ext").and_then(|e| e.pointer("/wisp.later/later")).and_then(Value::as_array).filter(|l| !l.is_empty())
    {
        let mut items = items.clone();
        items.sort_by_key(|l| l.get("at").and_then(Value::as_i64).unwrap_or(0));
        out.insert("later".into(), Value::Array(items));
    }
    Value::Object(out)
}

fn camel(k: &str) -> String {
    let mut out = String::with_capacity(k.len());
    let mut up = false;
    for c in k.chars() {
        if c == '_' {
            up = true;
        } else if up {
            out.extend(c.to_uppercase());
            up = false;
        } else {
            out.push(c);
        }
    }
    out
}

/// JS truthiness for a row field (`!!s.forLater`): there, and not null, false, 0 or "".
pub fn truthy(t: &Value, k: &str) -> bool {
    match t.get(k) {
        None | Some(Value::Null | Value::Bool(false)) => false,
        Some(Value::String(x)) => !x.is_empty(),
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(_) => true,
    }
}

/// What wisp.later says for a task that carries on once its limit starts over (`LIMIT_CARRY_ON`).
const LIMIT_CARRY_ON: &str = "Carry on from where the last run stopped at the usage limit.";

pub fn later(t: &Value) -> &[Value] {
    t.get("later").and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// The sidebar's sections, in the GUI's order and by its rules (shell-list `model/sections.ts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Section {
    Pinned,
    NeedsYou,
    Working,
    /// Waiting (the owner, 2026-12-12: Shipping and Scheduled are one section): a follow-up or check-in its agent
    /// scheduled, a CI run or PR checks it waits on, or its PR on its way to land with nothing about it wanting you
    Scheduled,
    /// saved for later (design/for-later.md)
    Later,
    Done,
    Archived,
}

impl Section {
    pub const ALL: [Self; 7] = [Self::Pinned, Self::NeedsYou, Self::Working, Self::Scheduled, Self::Later, Self::Done, Self::Archived];

    pub fn title(self) -> &'static str {
        match self {
            Self::Pinned => "Pinned",
            Self::NeedsYou => "Needs you",
            Self::Working => "Working",
            Self::Scheduled => "Waiting",
            Self::Later => "For later",
            Self::Done => "Done",
            Self::Archived => "Archived",
        }
    }

    /// A short name for the section's heading row in the list (`§done`).
    pub fn key(self) -> &'static str {
        match self {
            Self::Pinned => "§pinned",
            Self::NeedsYou => "§needs",
            Self::Working => "§working",
            Self::Scheduled => "§scheduled",
            Self::Later => "§later",
            Self::Done => "§done",
            Self::Archived => "§archived",
        }
    }

    pub fn of_key(k: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|x| x.key() == k)
    }

    /// Folded until opened, as the GUI starts them.
    pub fn folded_at_first(self) -> bool {
        matches!(self, Self::Done | Self::Archived)
    }

    /// Sections that honour manual task order (`runtime.taskOrder`): Done and Archived ignore it.
    pub fn is_orderable(self) -> bool {
        matches!(self, Self::NeedsYou | Self::Working | Self::Scheduled | Self::Later)
    }

    /// Where a task sits (a flat row, [`list_row`]). An archived one is in Archived; a pinned one leads; then For
    /// later, Waiting (scheduled), Working, Waiting (shipped), Needs you (asking, failed, or finished and not yet marked done) and Done.
    pub fn of(t: &Value) -> Self {
        let state = s(t, "state");
        if truthy(t, "archived") {
            return Self::Archived;
        }
        if truthy(t, "pinned") {
            return Self::Pinned;
        }
        if for_later(t) {
            return Self::Later;
        }
        if scheduled(t) {
            return Self::Scheduled;
        }
        let in_term = truthy(t, "tui") && truthy(t, "term") && state == "review";
        if matches!(state, "running" | "starting" | "queued") || in_term {
            return Self::Working;
        }
        if shipped(t) && !ship_needs_you(t) {
            return Self::Scheduled;
        }
        match state {
            "review" | "waiting" | "asking" | "error" => Self::NeedsYou,
            _ => Self::Done,
        }
    }
}

/// It waits by itself, for a time, a run or a pull request: nothing for you to do yet, wherever the row sits.
pub fn waiting(t: &Value) -> bool {
    scheduled(t) || shipped(t) && !ship_needs_you(t)
}

/// Saved for later: out of Needs you, Scheduled and Done meanwhile (sections.ts `isForLater`).
fn for_later(t: &Value) -> bool {
    truthy(t, "forLater")
        && !truthy(t, "archived")
        && !truthy(t, "reminder")
        && !truthy(t, "pending")
        && matches!(s(t, "state"), "review" | "done")
}

/// Waiting on follow-ups (sections.ts `isScheduled`): a finished one whose report still wants you stays in Needs you.
fn scheduled(t: &Value) -> bool {
    if truthy(t, "archived") || truthy(t, "forLater") {
        return false;
    }
    let held = t.get("held").filter(|h| !h.is_null());
    match s(t, "state") {
        "done" => !later(t).is_empty() || held.is_some_and(|h| truthy(h, "waiting")),
        "review" => {
            !truthy(t, "reminder")
                && held.is_none()
                && !truthy(t, "pending")
                && (!truthy(t, "tui") || !truthy(t, "term"))
                && (later(t).iter().any(|l| !truthy(l, "remind")) || awaits_run(t))
                && !report_needs_you(t)
        }
        _ => false,
    }
}

/// Its agent waits on a CI run it attached or a PR's checks (rows-view.ts `awaitsRun`, ship's `runs::wakes`):
/// Scheduled, not Needs you, until that ends.
fn awaits_run(t: &Value) -> bool {
    if t.get("waits").and_then(Value::as_array).is_some_and(|w| !w.is_empty()) {
        return true;
    }
    t.get("runs").and_then(Value::as_array).is_some_and(|runs| {
        runs.iter().any(|r| {
            let attempt = r.get("attempt").and_then(Value::as_u64).unwrap_or(1).max(1);
            let woke = r.get("woke").and_then(Value::as_u64).unwrap_or(0);
            r.get("wake") == Some(&Value::Bool(true)) && (s(r, "status") != "completed" || woke < attempt)
        })
    })
}

/// The report asks, says it is blocked, or stopped short (rows-view.ts `reportNeedsYou`).
///
/// One at its plan's limit with a time to carry on doesn't: it waits, as you or a setting chose.
fn report_needs_you(t: &Value) -> bool {
    if s(t, "halt") == "limit" && t.get("asks") != Some(&Value::Bool(true)) && later(t).iter().any(|x| s(x, "text") == LIMIT_CARRY_ON) {
        return false;
    }
    t.get("asks") == Some(&Value::Bool(true)) || s(t, "status") == "blocked" || !s(t, "halt").is_empty()
}

fn shipped(t: &Value) -> bool {
    s(t, "state") == "review" && (truthy(t, "shipping") || t.pointer("/pr/state").and_then(Value::as_str) == Some("OPEN"))
}

/// A shipped task whose PR wants you (a failing check, a conflict, changes asked) or whose report is unread
/// (rows-view.ts `shipNeedsYou`): back in Needs you.
fn ship_needs_you(t: &Value) -> bool {
    shipped(t)
        && (truthy(t, "unread")
            || t.pointer("/pr/checks/fail").and_then(Value::as_i64).is_some_and(|n| n > 0)
            || t.pointer("/pr/conflict") == Some(&Value::Bool(true))
            || t.pointer("/pr/review").and_then(Value::as_str) == Some("CHANGES_REQUESTED"))
}

/// Why an open PR wants you, in a word or two after its number on the row (ship's `prWhy`, model/pr.ts): what
/// `ship_needs_you` moved it to Needs you for, said rather than left to the dot's colour. Conflicts first.
pub fn pr_why(t: &Value) -> Option<String> {
    if t.pointer("/pr/state").and_then(Value::as_str) != Some("OPEN") {
        return None;
    }
    if t.pointer("/pr/conflict") == Some(&Value::Bool(true)) {
        let fixing = matches!(t.pointer("/conflictFix/step").and_then(Value::as_str), Some("fixing" | "pushing"));
        return Some(if fixing { "Fixing conflicts" } else { "Conflicts" }.to_owned());
    }
    match t.pointer("/pr/checks/fail").and_then(Value::as_i64) {
        Some(1) => return Some("1 check failing".to_owned()),
        Some(n) if n > 1 => return Some(format!("{n} checks failing")),
        _ => {}
    }
    (t.pointer("/pr/review").and_then(Value::as_str) == Some("CHANGES_REQUESTED")).then(|| "Changes requested".to_owned())
}

/// A project: its name (the id), its folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub id: String,
    pub path: String,
    /// the machine it's on, as the list follows it: "" the TUI's own (this computer, or the one `/machine` picked),
    /// else a machine All computers follows
    pub on: String,
    /// whether its tasks each get a worktree, when the project says so itself
    pub own_tree: Option<bool>,
}

impl Project {
    /// A `project` row of the `config` topic (`{id: <name>, body: {path, …}}`), its folder tidied as the GUI's
    /// `projectList` does (`/repo/.` and a trailing `/` held none of its tasks).
    pub fn of(id: &str, v: &Value) -> Self {
        let mut path = v.pointer("/body/path").or_else(|| v.get("path")).and_then(Value::as_str).unwrap_or_default().to_owned();
        while path.ends_with("/.") {
            path.truncate(path.len() - 2);
        }
        while path.len() > 1 && path.ends_with('/') {
            path.pop();
        }
        let own_tree = v.pointer("/body/worktree/enabled").or_else(|| v.pointer("/worktree/enabled")).and_then(Value::as_bool);
        Self { id: id.to_owned(), path, on: String::new(), own_tree }
    }
}

/// The projects the list files tasks under, from each followed machine's `config` topic.
#[derive(Debug, Default)]
pub struct Projects {
    pub list: Vec<Project>,
    /// by (machine id, "" for the TUI's own; name)
    raw: BTreeMap<(String, String), Value>,
}

impl Projects {
    /// The `config` topic of machine `on` (None: the TUI's own): its `project` rows, kept as the GUI's project list reads
    /// them (by name). A snapshot replaces that machine's projects alone; each keeps its own folder, which its tasks'
    /// folders are in.
    pub fn fold_on(&mut self, on: Option<&str>, rows: Option<Vec<Row>>, ops: Vec<EntityOp>) {
        let m = on.unwrap_or_default().to_owned();
        if let Some(rows) = rows {
            self.raw.retain(|(x, _), _| *x != m);
            self.raw.extend(rows.into_iter().filter(|r| r.e == "project").map(|r| ((m.clone(), r.id), r.v)));
        }
        for op in ops.into_iter().filter(|o| o.e == "project") {
            let key = (m.clone(), op.id);
            match op.change {
                Change::Upsert { v } => {
                    self.raw.insert(key, v);
                }
                Change::Del => {
                    self.raw.remove(&key);
                }
                Change::Patch { ops } => {
                    if let Some(v) = self.raw.get_mut(&key) {
                        let _ = wisp_protocol::apply_patch(v, &ops);
                    }
                }
                Change::Append { .. } => {}
            }
        }
        self.list = self.raw.iter().map(|((on, id), v)| Project { on: on.clone(), ..Project::of(id, v) }).collect();
    }

    /// The projects by name, each once (two machines may both have a `wisp`).
    pub fn names(&self) -> Vec<String> {
        let mut v: Vec<String> = self.list.iter().map(|p| p.id.clone()).collect();
        v.dedup();
        v.sort();
        v.dedup();
        v
    }
}

/// Extract a deduplicated list of non-empty task ids from a `runtime.taskOrder` setting row (`{ value: [...] }`).
pub fn parse_task_order(v: &Value) -> Vec<String> {
    let arr = v.get("value").unwrap_or(v).as_array();
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for item in arr.into_iter().flatten() {
        if let Some(id) = item.as_str().filter(|x| !x.is_empty())
            && seen.insert(id.to_owned())
        {
            out.push(id.to_owned());
        }
    }
    out
}

fn prune_order(order: &[String], live: Option<&BTreeSet<String>>, keep: Option<&BTreeSet<String>>) -> Vec<String> {
    match live {
        None => order.to_vec(),
        Some(live) => order.iter().filter(|id| live.contains(*id) || keep.is_some_and(|k| k.contains(*id))).cloned().collect(),
    }
}

/// Put `id` first in `order` so it leads whichever orderable section holds it.
pub fn move_to_top(order: &[String], id: &str, live: Option<&BTreeSet<String>>) -> Vec<String> {
    let mut out = Vec::with_capacity(order.len() + 1);
    out.push(id.to_owned());
    out.extend(prune_order(order, live, None).into_iter().filter(|x| x != id));
    out
}

/// Remove `id` from `order` so it returns to automatic sorting in its section.
pub fn reset_order(order: &[String], id: &str, live: Option<&BTreeSet<String>>) -> Vec<String> {
    prune_order(order, live, None).into_iter().filter(|x| x != id).collect()
}

/// Reorder `moved` before `before` (or to the end when None) inside one section whose displayed ids are `section_ids`.
/// Mirrors `plugins/shell-list/ui/src/model/order.ts`: keeps every other section's entries untouched.
pub fn reorder_in_section(
    order: &[String],
    section_ids: &[String],
    moved: &str,
    before: Option<&str>,
    live: Option<&BTreeSet<String>>,
) -> Vec<String> {
    if !section_ids.iter().any(|x| x == moved) {
        return order.to_vec();
    }
    let mut next: Vec<String> = section_ids.iter().filter(|x| *x != moved).cloned().collect();
    let at = before.and_then(|b| next.iter().position(|x| x == b)).unwrap_or(next.len());
    next.insert(at, moved.to_owned());
    if next == section_ids {
        return order.to_vec();
    }
    let ranked: BTreeSet<&str> = order.iter().map(String::as_str).collect();
    let pos = next.iter().position(|x| x == moved).unwrap_or(0);
    let last_ranked = next.iter().rposition(|x| ranked.contains(x.as_str())).unwrap_or(0);
    let cut = pos.max(last_ranked);
    let prefix: Vec<String> = next.into_iter().take(cut + 1).collect();

    let in_sec: BTreeSet<&str> = section_ids.iter().map(String::as_str).collect();
    let keep: BTreeSet<String> = prefix.iter().cloned().collect();
    let cleaned = prune_order(order, live, Some(&keep));
    let insert_at = cleaned.iter().position(|x| in_sec.contains(x.as_str())).unwrap_or(0);
    let mut others: Vec<String> = cleaned.into_iter().filter(|x| !in_sec.contains(x.as_str())).collect();
    let pos_in = insert_at.min(others.len());
    others.splice(pos_in..pos_in, prefix);
    others
}

/// Move `id` up (`-1`) or down (`+1`) one position within `section_ids`.
pub fn move_step(order: &[String], section_ids: &[String], id: &str, delta: isize, live: Option<&BTreeSet<String>>) -> Vec<String> {
    let Some(i) = section_ids.iter().position(|x| x == id) else { return order.to_vec() };
    let Ok(j) = isize::try_from(i).and_then(|x| usize::try_from(x + delta)) else { return order.to_vec() };
    if j >= section_ids.len() {
        return order.to_vec();
    }
    let before = if delta > 0 { section_ids.get(j + 1).map(String::as_str) } else { section_ids.get(j).map(String::as_str) };
    reorder_in_section(order, section_ids, id, before, live)
}

/// The project a folder is in: the one whose folder holds it, the deepest when they nest (rows-view.ts `projectOf`).
fn project_of<'a>(cwd: &str, projects: &'a [Project]) -> Option<&'a Project> {
    if cwd.is_empty() {
        return None;
    }
    projects
        .iter()
        .filter(|p| !p.path.is_empty() && (cwd == p.path || cwd.strip_prefix(p.path.as_str()).is_some_and(|r| r.starts_with('/'))))
        .max_by_key(|p| p.path.len())
}

/// The project a task belongs to (rows-view.ts `projectOfRow`): a worktree run's is the repo its worktree came from,
/// else the one its folder is in, else the one its summary names.
pub fn project_of_row<'a>(t: &Value, projects: &'a [Project]) -> Option<&'a Project> {
    let root = t.pointer("/ext/wisp.worktrees/root").and_then(Value::as_str).unwrap_or_default();
    project_of(root, projects)
        .or_else(|| project_of(s(t, "cwd"), projects))
        .or_else(|| Some(s(t, "project")).filter(|n| !n.is_empty()).and_then(|n| called(n, projects)))
}

/// The project a worktree's row names: by its repo's folder, which stays the same when the project is renamed. Two with
/// that folder name, or none: the one with that name.
fn called<'a>(folder: &str, projects: &'a [Project]) -> Option<&'a Project> {
    let mut there = projects.iter().filter(|p| p.path.rsplit('/').next() == Some(folder));
    match (there.next(), there.next()) {
        (Some(p), None) => Some(p),
        _ => projects.iter().find(|p| p.id == folder),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use serde_json::json;
    use wisp_protocol::{Change, EntityOp, PatchOp, Row, Topic};

    use super::*;
    use crate::model::Tasks;

    #[test]
    fn a_worktrees_task_stays_with_its_project_when_that_is_renamed() {
        let p = |id: &str, path: &str| Project::of(id, &json!({ "path": path }));
        let row = json!({ "cwd": "/home/worktrees/web-01a2", "project": "web" });
        let of = |l: &[Project]| project_of_row(&row, l).map(|p| p.id.clone());
        assert_eq!(of(&[p("shop", "/w/web"), p("api", "/w/api")]).as_deref(), Some("shop"));
        assert_eq!(of(&[p("shop", "/w/web"), p("web", "/w/site")]).as_deref(), Some("shop"), "its folder says it, not a name taken since");
        assert_eq!(of(&[p("a", "/x/web"), p("web", "/w/web")]).as_deref(), Some("web"), "two such folders: the name");
        assert_eq!(of(&[p("a", "/x/web"), p("b", "/w/web")]), None);
    }

    /// The list topic's rows as the server sends them: hot columns at the top, `cwd` in `body`, the list's own
    /// fields in `summary`. The sidebar reads all three, and a patch to the summary moves a task between sections.
    #[test]
    fn a_list_row_reads_its_body_and_summary() {
        let mut t = Tasks::default();
        let raw = json!({ "id": "s1", "title": "Fix", "state": "review", "updated_at": 5, "body": { "cwd": "/w/api", "state": "ignored" }, "summary": { "status": "blocked", "forLater": { "at": 9 } } });
        t.fold(Some(vec![Row { e: "session".into(), id: "s1".into(), v: raw }]), Vec::new());
        let row = &t.rows["s1"];
        assert_eq!((s(row, "cwd"), s(row, "status"), s(row, "state")), ("/w/api", "blocked", "review"), "the top wins over the body");
        assert_eq!(Section::of(row), Section::Later);
        let op = EntityOp {
            topic: Topic::parse("list").unwrap(),
            e: "session".into(),
            id: "s1".into(),
            change: Change::Patch { ops: vec![PatchOp::Replace { path: "/summary/forLater".into(), value: Value::Null }] },
        };
        assert_eq!(t.fold(None, vec![op]), vec!["s1".to_owned()]);
        assert_eq!(Section::of(&t.rows["s1"]), Section::NeedsYou, "unsaved: back in Needs you, its report says blocked");
        let del = EntityOp { topic: Topic::parse("list").unwrap(), e: "session".into(), id: "s1".into(), change: Change::Del };
        t.fold(None, vec![del]);
        assert!(t.rows.is_empty());
    }

    /// A task whose agent waits on an attached CI run (`wisp_run`) or a PR's checks is in Scheduled, not Needs you, until
    /// the run ends and wakes it (owner, 2026-12-12; rows-view.ts `awaitsRun`).
    #[test]
    fn a_task_waiting_on_its_run_is_scheduled() {
        let run = |status: &str, woke: u64| json!({ "workflow": "release", "number": 232, "attempt": 1, "status": status, "wake": true, "woke": woke });
        let row = |extra: Value| {
            let mut t = json!({ "state": "review", "unread": true, "status": "done" });
            t.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            t
        };
        assert_eq!(Section::of(&row(json!({ "runs": [run("in_progress", 0)] }))), Section::Scheduled);
        assert_eq!(Section::of(&row(json!({ "runs": [run("completed", 0)] }))), Section::Scheduled, "ended, not told yet");
        assert_eq!(Section::of(&row(json!({ "waits": [{ "number": 1510 }] }))), Section::Scheduled);
        assert_eq!(Section::of(&row(json!({ "runs": [run("completed", 1)] }))), Section::NeedsYou, "it woke");
        assert_eq!(Section::of(&row(json!({ "runs": [run("in_progress", 0)], "asks": true }))), Section::NeedsYou, "it asks you");
    }

    /// Shipping and Scheduled are one section, Waiting (owner, 2026-12-12): a quiet shipped PR waits there too.
    #[test]
    fn a_shipped_pr_waits_with_what_is_scheduled() {
        assert_eq!(Section::Scheduled.title(), "Waiting");
        let open = json!({ "state": "review", "pr": { "state": "OPEN", "checks": { "pass": 2, "fail": 0 } } });
        assert_eq!(Section::of(&open), Section::Scheduled);
        let failing = json!({ "state": "review", "pr": { "state": "OPEN", "checks": { "pass": 1, "fail": 1 } } });
        assert_eq!(Section::of(&failing), Section::NeedsYou);
    }

    /// A shipped task back in Needs you says why on its row: the PR's number, then what it wants (ship's `prWhy`).
    #[test]
    fn a_pr_that_wants_you_says_why() {
        let pr = |v: Value| json!({ "state": "review", "pr": v });
        assert_eq!(pr_why(&pr(json!({ "number": 1507, "state": "OPEN", "checks": { "pending": 4 } }))), None, "quiet");
        assert_eq!(
            pr_why(&pr(json!({ "number": 1507, "state": "OPEN", "conflict": true, "checks": { "fail": 1 } }))).as_deref(),
            Some("Conflicts")
        );
        let mut fixing = pr(json!({ "number": 1507, "state": "OPEN", "conflict": true }));
        fixing["conflictFix"] = json!({ "step": "fixing" });
        assert_eq!(pr_why(&fixing).as_deref(), Some("Fixing conflicts"));
        assert_eq!(pr_why(&pr(json!({ "state": "OPEN", "checks": { "fail": 1 } }))).as_deref(), Some("1 check failing"));
        assert_eq!(pr_why(&pr(json!({ "state": "OPEN", "checks": { "fail": 3 } }))).as_deref(), Some("3 checks failing"));
        assert_eq!(pr_why(&pr(json!({ "state": "OPEN", "review": "CHANGES_REQUESTED" }))).as_deref(), Some("Changes requested"));
        assert_eq!(pr_why(&pr(json!({ "state": "MERGED", "conflict": true }))), None, "a merged PR wants nothing");
    }
}
