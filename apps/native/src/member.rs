//! A crew member, changed: who they are and how they work, what they know, what starts them and who they hand work to,
//! and members given to or taken from someone else.

use rune::{FileDialogOptions, PopupItem, PopupMenu, Tx};
use serde_json::{Value, json};
use wisp_view::model::s;

use crate::crew::of;
use crate::desk::{Field, Kind, Sheet, field};
use crate::link::{For, Then};
use crate::spirit;
use crate::state::{App, Page};

/// The most files a member can know by heart.
const KIT_MOST: usize = 24;

/// Members ready to work: a face, a name, what they do, when they start, what else starts them, their brief.
pub const READY: [(&str, &str, &str, &str, &str, &str); 6] = [
    (
        "bean.teal.visor.smile.halo",
        "Vera",
        "Checks finished work",
        "",
        "task.finished",
        "When a task finishes, check its work: read it with wisp_session, run the tests, try the change and look for what it missed. When something is wrong, send that task a follow-up saying exactly what to fix. When it holds up, stay quiet.",
    ),
    (
        "ghost.sky.visor.flat.antenna",
        "Scout",
        "Watches CI",
        "*/30 * * * *",
        "ci.failed",
        "Watch CI on the default branch (`gh run list`). When a run fails, find the cause in its logs (`gh run view <id> --log-failed`) and fix it on a branch, or say why it is flaky. When everything is green, stay quiet.",
    ),
    (
        "blob.violet.wide.flat.headphones",
        "Quill",
        "Reviews pull requests",
        "0 * * * *",
        "",
        "Review pull requests that are new or changed since your last check-in (`gh pr list`, `gh pr diff`). Look for bugs, missing tests and risky changes, worst first, one short review per PR. Never push, approve or merge.",
    ),
    (
        "bean.amber.happy.smile.leaf",
        "Sorter",
        "Sorts new issues",
        "0 9 * * 1-5",
        "",
        "Read new GitHub issues. Spot duplicates, note missing repro steps, and list the ones worth doing first with a one-line plan each. Never close an issue.",
    ),
    (
        "star.lime.dots.grin.beanie",
        "Tinker",
        "Keeps dependencies fresh",
        "0 9 * * 1",
        "",
        "Check for outdated and vulnerable dependencies (`npm outdated`, `npm audit`, or the project's own). Update the safe ones on a branch, run the tests, and report what changed and what needs a decision.",
    ),
    (
        "drop.rose.happy.cat.halo",
        "Echo",
        "Writes release notes",
        "0 17 * * 5",
        "",
        "Read what merged this week (git log, merged PRs) and draft the CHANGELOG entries in the project's voice. Leave them uncommitted for me to review.",
    ),
];

/// What else can start them, and how it's said.
pub const EVENTS: [(&str, &str); 7] = [
    ("task.finished", "When a task finishes"),
    ("task.failed", "When a task fails"),
    ("task.done", "When you settle a task"),
    ("pr.created", "When a task opens a pull request"),
    ("pr.review_requested", "When a review is asked of you"),
    ("issue.opened", "When an issue is opened"),
    ("ci.failed", "When CI fails"),
];

pub(crate) fn all<'a>(m: &'a Value, k: &str) -> &'a [Value] {
    m.get(k).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// A name nobody in the crew has yet: Vera, Vera 2, Vera 3.
#[must_use]
pub fn free_name(want: &str, crew: &[Value]) -> String {
    let taken = |n: &str| crew.iter().any(|m| s(m, "name").eq_ignore_ascii_case(n));
    if !taken(want) {
        return want.to_owned();
    }
    (2..1000).map(|i| format!("{want} {i}")).find(|n| !taken(n)).unwrap_or_default()
}

/// The list without its `i`th.
#[must_use]
pub fn less(list: &[Value], i: usize) -> Value {
    list.iter().enumerate().filter(|(n, _)| *n != i).map(|(_, x)| x.clone()).collect()
}

/// The list with this one after it, once.
#[must_use]
pub fn more(list: &[Value], one: Value) -> Value {
    let mut v = list.to_vec();
    if !v.contains(&one) {
        v.push(one);
    }
    json!(v)
}

/// Files dropped on a member that are all Markdown: what they know. Anything else goes with the message.
pub fn kit_of(paths: &[std::path::PathBuf]) -> Option<Vec<Value>> {
    let md = |p: &std::path::PathBuf| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("md"));
    if paths.is_empty() || !paths.iter().all(md) {
        return None;
    }
    let one = |p: &std::path::PathBuf| {
        let words = std::fs::read_to_string(p).ok()?;
        Some(kit_file(&p.file_name()?.to_string_lossy(), &words))
    };
    paths.iter().map(one).collect()
}

/// A file someone wrote for an agent: a SKILL.md with its name and when to read it on top, or plain instructions.
#[must_use]
pub fn kit_file(name: &str, words: &str) -> Value {
    let (mut own, mut when, mut body) = (String::new(), String::new(), words.trim());
    if let Some((top, rest)) = words.trim_start().strip_prefix("---\n").and_then(|x| x.split_once("\n---")) {
        for line in top.lines() {
            let clean = |v: &str| v.trim().trim_matches(['"', '\'']).to_owned();
            match line.split_once(':') {
                Some(("name", v)) => own = clean(v),
                Some(("description", v)) => when = clean(v),
                _ => {}
            }
        }
        body = rest.trim();
    }
    if name.eq_ignore_ascii_case("skill.md") || (!own.is_empty() && !when.is_empty()) {
        let n = if own.is_empty() { name.rsplit_once('.').map_or(name, |x| x.0).to_owned() } else { own };
        let n = slug(&n);
        let when = if when.is_empty() { format!("Use for {}.", n.replace('-', " ")) } else { when };
        return json!({ "kind": "skill", "name": n, "description": when, "body": body, "on": true });
    }
    json!({ "kind": "rules", "name": name, "body": body, "on": true })
}

fn slug(n: &str) -> String {
    let l: String = n.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    l.split('-').filter(|x| !x.is_empty()).collect::<Vec<_>>().join("-")
}

/// The kit with these files in it: one of the same kind and name is written over.
#[must_use]
pub fn joined(kit: &[Value], files: Vec<Value>) -> Vec<Value> {
    let mut out = kit.to_vec();
    for mut f in files {
        let same = |x: &Value| s(x, "kind") == s(&f, "kind") && s(x, "name").eq_ignore_ascii_case(s(&f, "name"));
        match out.iter().position(same) {
            Some(i) => {
                f["id"] = out[i]["id"].clone();
                out[i] = f;
            }
            None => out.push(f),
        }
    }
    out
}

/// What starts them, in words.
#[must_use]
pub fn wake_said(w: &Value) -> String {
    let on = s(w, "on");
    if on == "crew.reported" {
        let who = w.pointer("/match/member").and_then(Value::as_str).unwrap_or_default();
        return if who.is_empty() { "After anyone's report".to_owned() } else { format!("After {who} reports") };
    }
    EVENTS.iter().find(|x| x.0 == on).map_or_else(|| on.replace(['.', '_'], " "), |x| x.1.to_owned())
}

/// Everything that starts them besides you: their wakes, or the short names an older row has.
#[must_use]
pub fn wakes(m: &Value) -> Vec<Value> {
    let w = all(m, "wakes");
    if !w.is_empty() {
        return w.to_vec();
    }
    all(m, "on")
        .iter()
        .filter_map(Value::as_str)
        .map(|k| {
            let on = match k {
                "finished" => "task.finished",
                "done" => "task.done",
                "ci" => "ci.failed",
                x => x,
            };
            json!({ "on": on })
        })
        .collect()
}

/// The longest name the wisp takes.
const NAME: usize = 24;

/// Said while it's typed, not once it's sent.
fn name_fits(_: &App, v: &Value) -> String {
    match s(v, "name").chars().count() {
        n if n > NAME => format!("A name has up to {NAME} letters: this one has {n}."),
        _ => String::new(),
    }
}

impl App {
    /// A change to a member: theirs on screen at once, then on the wisp.
    pub fn change_member(&mut self, id: &str, body: Value) {
        if let Some(m) = self.crew.iter_mut().find(|m| s(m, "id") == id).and_then(Value::as_object_mut) {
            for (k, v) in body.as_object().into_iter().flatten() {
                m.insert(k.clone(), v.clone());
            }
        }
        let mut a = body;
        a["id"] = json!(id);
        self.link.cmd("crew.update", a, For::CrewMoved);
    }

    /// Every agent and model there is, as one choice: `claude|opus`.
    pub(crate) fn runs(&self, now: &str) -> Vec<(String, String)> {
        let mut v: Vec<(String, String)> = Vec::new();
        for a in &self.agents {
            if !a.models.iter().any(|m| m.0.is_empty()) {
                v.push((format!("{}|", a.id), a.name.clone()));
            }
            for (m, name) in &a.models {
                let label = if m.is_empty() { a.name.clone() } else { format!("{}, {name}", a.name) };
                v.push((format!("{}|{m}", a.id), label));
            }
        }
        if !now.is_empty() && !v.iter().any(|x| x.0 == now) {
            let (a, m) = now.split_once('|').unwrap_or((now, ""));
            let (a, m) = self.named(a, m);
            v.insert(0, (now.to_owned(), if m.is_empty() { a } else { format!("{a}, {m}") }));
        }
        v
    }

    pub(crate) fn how_hard(&self, agent: &str, now: &str) -> Vec<(String, String)> {
        let mut v = vec![(String::new(), "As usual".to_owned())];
        let own = self.agents.iter().find(|a| a.id == agent).map_or_default(|a| a.efforts.clone());
        v.extend(own.iter().map(|e| (e.clone(), crate::ui::prompt::effort_name(e))));
        if !now.is_empty() && !own.iter().any(|e| e == now) {
            v.push((now.to_owned(), crate::ui::prompt::effort_name(now)));
        }
        v
    }

    fn fields_of(&self, m: &Value) -> Vec<Field> {
        let run = format!("{}|{}", s(m, "agent"), s(m, "model"));
        let modes = crate::ui::prompt::MODES.iter().map(|x| (x.0.to_owned(), x.1.to_owned())).collect();
        let place = [("", "The project itself"), ("job", "A copy for each job"), ("own", "A copy of their own")];
        let or = |v: &str, d: &str| if v.is_empty() { d.to_owned() } else { v.to_owned() };
        let mut v = vec![
            field("name", "Name", Kind::Line).must().hint("Ada").is(s(m, "name")),
            field("role", "What they do", Kind::Line).hint("Reviews every pull request").is(s(m, "role")),
            field("brief", "Brief, in every job", Kind::Area)
                .hint("What they look after, how you like it done, and what they should never do")
                .is(s(m, "brief")),
            field("cron", "When they start by themselves", Kind::Line)
                .hint("Never. Or: every weekday at 9:00")
                .is(&said_when(s(m, "cron"))),
            field("run", "Runs on", Kind::Pick(self.runs(&run))).is(&run),
            field("effort", "How hard they think", Kind::Pick(self.how_hard(s(m, "agent"), s(m, "effort")))).is(s(m, "effort")),
            field("mode", "How far they go", Kind::Pick(modes)).is(&or(s(m, "mode"), "auto")),
            field("cwd", "Project", Kind::Pick(self.folders("No project", s(m, "cwd")))).is(s(m, "cwd")),
            field("sandbox", "Works in", Kind::Pick(place.iter().map(|x| (x.0.to_owned(), x.1.to_owned())).collect())).is(s(m, "sandbox")),
        ];
        if !self.machines.is_empty() {
            let mut l = vec![(String::new(), "This computer".to_owned())];
            l.extend(self.machines.iter().map(|x| (s(x, "id").to_owned(), s(x, "name").to_owned())));
            v.push(field("machine", "Computer", Kind::Pick(l)).is(s(m, "machine")));
        }
        let n = m.get("parallel").and_then(Value::as_i64).unwrap_or(2).to_string();
        let at_once = (1..=5).map(|i| (i.to_string(), i.to_string())).collect();
        v.push(field("parallel", "Jobs at once", Kind::Pick(at_once)).is(&n));
        v
    }

    /// What a form's words are as a member's: every field said, so an emptied one is emptied.
    fn member_body(v: &Value, cron: &str) -> Value {
        let mut b = json!({});
        for k in ["name", "role", "brief", "cron", "effort", "mode", "cwd", "sandbox"] {
            b[k] = json!(s(v, k));
        }
        // words nobody changed are the schedule that was there, whatever it was
        if s(v, "cron") == said_when(cron) {
            b["cron"] = json!(cron);
        }
        if v.get("machine").is_some() {
            b["machine"] = json!(s(v, "machine"));
        }
        let (a, m) = s(v, "run").split_once('|').unwrap_or_default();
        (b["agent"], b["model"]) = (json!(a), json!(m));
        b["parallel"] = json!(s(v, "parallel").parse::<i64>().unwrap_or(2));
        b
    }

    pub fn edit_member(&mut self, id: &str, tx: &mut Tx) {
        let Some(m) = self.member(id).cloned() else { return };
        let (of, cron) = (id.to_owned(), s(&m, "cron").to_owned());
        let mut sheet = Sheet::new(&format!("Edit {}", s(&m, "name")), "Save", move |a, v| {
            let mut b = Self::member_body(&v, &cron);
            b["id"] = json!(of);
            a.act("crew.update", b, "", &[]);
        });
        sheet.fields = self.fields_of(&m);
        sheet = sheet.says(name_fits);
        self.open_sheet(sheet, tx);
    }

    /// Someone new: from nothing, one that's ready, or one somebody gave you.
    pub fn add_member(&mut self, at: &str, tx: &mut Tx) {
        let mut m = PopupMenu::new().item(PopupItem::new("own", "Your own…")).separator();
        for (i, x) in READY.iter().enumerate() {
            m = m.item(PopupItem::new(format!("ready-{i}"), format!("{}: {}", x.1, crate::compose::lower(x.2))));
        }
        m = m.separator().item(PopupItem::new("shared", "Someone shared with you…"));
        tx.popup_menu(m, at, |a: &mut Self, picked, tx| match picked {
            Some("own") => a.new_member(&json!({}), None, tx),
            Some("shared") => a.shared_with_you(tx),
            Some(x) => {
                if let Some(r) = x.strip_prefix("ready-").and_then(|i| i.parse::<usize>().ok()).and_then(|i| READY.get(i)) {
                    let wakes = if r.4.is_empty() { json!([]) } else { json!([{ "on": r.4 }]) };
                    let v =
                        json!({ "avatar": r.0, "name": free_name(r.1, &a.crew), "role": r.2, "cron": r.3, "wakes": wakes, "brief": r.5 });
                    a.new_member(&v, None, tx);
                }
            }
            None => {}
        });
    }

    /// The form of someone new, filled with what's known; `task` makes that task theirs.
    pub fn new_member(&mut self, from: &Value, task: Option<String>, tx: &mut Tx) {
        let mut m = from.clone();
        for (k, v) in [("agent", &self.pick.agent), ("model", &self.pick.model), ("mode", &self.pick.mode)] {
            if s(&m, k).is_empty() {
                m[k] = json!(v);
            }
        }
        if m.get("cwd").is_none() {
            let p = self.tasks.projects.list.iter().find(|p| p.id == self.pick.project).map_or("", |p| p.path.as_str());
            m["cwd"] = json!(p);
        }
        let (avatar, cron, wakes) = (s(&m, "avatar").to_owned(), s(&m, "cron").to_owned(), m.get("wakes").cloned());
        let title = if task.is_some() { "Add it to your crew" } else { "Add a member" };
        let mut sheet = Sheet::new(title, "Add", move |a, v| {
            let mut b = Self::member_body(&v, &cron);
            if !avatar.is_empty() {
                b["avatar"] = json!(avatar);
            }
            if let Some(w) = &wakes {
                b["wakes"] = w.clone();
            }
            if let Some(t) = &task {
                a.act("crew.adopt", json!({ "sessionId": t, "member": b }), "", &[]);
            } else {
                b["checkin"] = json!(false);
                a.act("crew.create", b, "", &[]);
            }
        });
        if m.get("wakes").and_then(Value::as_array).is_some_and(|w| !w.is_empty()) {
            let on: Vec<String> = all(&m, "wakes").iter().map(|w| crate::compose::lower(&wake_said(w))).collect();
            sheet = sheet.note(format!("They also start {}.", on.join(" and ")));
        }
        sheet.fields = self.fields_of(&m);
        sheet = sheet.says(name_fits);
        self.open_sheet(sheet, tx);
    }

    /// A task you like working with, as someone you can call again: its agent, its project, its name to change.
    pub fn adopt(&mut self, task: &str, tx: &mut Tx) {
        let Some(t) = self.task(task) else { return };
        let m = json!({ "agent": s(t, "agent"), "model": s(t, "model"), "effort": s(t, "effort"), "mode": s(t, "mode"), "cwd": s(t, "cwd"), "role": s(t, "title") });
        self.new_member(&m, Some(task.to_owned()), tx);
    }

    /// Whether a task can be made a member's: not one already, nor a helper's.
    #[must_use]
    pub fn can_adopt(&self, task: &str) -> bool {
        self.machine_of(task).is_none()
            && self.task(task).is_some_and(|t| of(t).is_empty() && s(t, "parentId").is_empty() && s(t, "kind").is_empty())
    }

    pub fn edit_notebook(&mut self, id: &str, tx: &mut Tx) {
        let Some(m) = self.member(id) else { return };
        let of = id.to_owned();
        let sheet = Sheet::new(&format!("{}'s notebook", s(m, "name")), "Save", move |a, v| {
            a.change_member(&of, json!({ "notebook": s(&v, "notebook") }));
        })
        .note("What they keep between jobs. They write in it too.")
        .with(field("notebook", "", Kind::Area).is(s(m, "notebook")));
        self.open_sheet(sheet, tx);
    }

    /// What can be put in what they know.
    pub fn add_kit(&mut self, id: &str, tx: &mut Tx) {
        let Some(m) = self.member(id) else { return };
        let name = s(m, "name").to_owned();
        let menu = PopupMenu::new()
            .item(PopupItem::new("ask", format!("Ask {name} to propose some…")))
            .separator()
            .item(PopupItem::new("rules", "Instructions for every job…"))
            .item(PopupItem::new("skill", "A skill for some jobs…"))
            .item(PopupItem::new("files", "Files…"))
            .item(PopupItem::new("here", "What's on this computer…"));
        let of = id.to_owned();
        tx.popup_menu(menu, "kit-add", move |a: &mut Self, picked, tx| match picked {
            Some("ask") => a.ask_kit(&of, tx),
            Some("rules") => a.write_kit(&of, None, false, tx),
            Some("skill") => a.write_kit(&of, None, true, tx),
            Some("files") => {
                let of = of.clone();
                crate::pick::files(tx, FileDialogOptions::default(), move |a, l, _| {
                    a.words_of(l, move |a, l| {
                        let got: Vec<Value> = l.iter().map(|(name, words)| kit_file(name, words)).collect();
                        if got.is_empty() {
                            a.say("Those files aren't text".to_owned());
                        } else {
                            a.join_kit(&of, got);
                        }
                    });
                });
            }
            Some("here") => a.kit_here(&of),
            _ => {}
        });
    }

    pub fn join_kit(&mut self, id: &str, files: Vec<Value>) {
        let Some(m) = self.member(id) else { return };
        let kit = joined(all(m, "kit"), files);
        if kit.len() > KIT_MOST {
            self.say(format!("They can know {KIT_MOST} files at most. Remove one first"));
            return;
        }
        self.change_member(id, json!({ "kit": kit }));
    }

    /// One of their files, or a new one, to write.
    pub fn write_kit(&mut self, id: &str, at: Option<usize>, skill: bool, tx: &mut Tx) {
        let Some(m) = self.member(id) else { return };
        let was = at.and_then(|i| all(m, "kit").get(i)).cloned();
        let skill = was.as_ref().map_or(skill, |k| s(k, "kind") == "skill");
        let title = match (&was, skill) {
            (Some(k), _) => s(k, "name").to_owned(),
            (None, true) => format!("A skill for {}", s(m, "name")),
            (None, false) => format!("Instructions for {}", s(m, "name")),
        };
        let had = was.clone().unwrap_or_default();
        let (of, before) = (id.to_owned(), had.clone());
        let mut sheet = Sheet::new(&title, if was.is_some() { "Save" } else { "Add" }, move |a, v| {
            let mut f = before.clone();
            for (k, x) in v.as_object().into_iter().flatten() {
                f[k] = x.clone();
            }
            f["kind"] = json!(if skill { "skill" } else { "rules" });
            if skill {
                f["name"] = json!(slug(s(&f, "name")));
            }
            if f.get("on").is_none() {
                f["on"] = json!(true);
            }
            match at {
                Some(i) => {
                    let Some(m) = a.member(&of) else { return };
                    let mut kit = all(m, "kit").to_vec();
                    if let Some(k) = kit.get_mut(i) {
                        *k = f;
                    }
                    a.change_member(&of, json!({ "kit": kit }));
                }
                None => a.join_kit(&of, vec![f]),
            }
        })
        .with(field("name", "Name", Kind::Line).must().hint(if skill { "release-notes" } else { "AGENTS.md" }).is(s(&had, "name")));
        if skill {
            let when = field("description", "When to use it", Kind::Line).must().hint("Writing release notes or a changelog entry");
            sheet = sheet.with(when.is(s(&had, "description")));
        }
        let hint = if skill { "1. Read the commits since the last tag" } else { "Run the tests before you report. Never push to main." };
        sheet =
            sheet.with(field("body", if skill { "What to do" } else { "In every job" }, Kind::Area).must().hint(hint).is(s(&had, "body")));
        if let Some(i) = at {
            sheet = sheet.with(field("on", "In use", Kind::Switch).on(had.get("on") != Some(&json!(false))));
            let of = id.to_owned();
            sheet = sheet.also("Remove it", move |a| {
                a.sheet = None;
                if let Some(m) = a.member(&of) {
                    let kit = less(all(m, "kit"), i);
                    a.change_member(&of, json!({ "kit": kit }));
                }
            });
        }
        self.open_sheet(sheet, tx);
    }

    /// They study their work and come back with files to keep; you pick.
    fn ask_kit(&mut self, id: &str, tx: &mut Tx) {
        let Some(m) = self.member(id) else { return };
        let of = id.to_owned();
        let role = if s(m, "role").is_empty() { "engineer" } else { s(m, "role") };
        let sheet = Sheet::new(&format!("Ask {} to propose some", s(m, "name")), "Ask", move |a, v| {
            a.act("crew.assign", json!({ "id": of, "prompt": s(&v, "prompt"), "kit": true }), "They're on it. What they propose comes back here", &[]);
        })
        .note("They read their brief, their notebook and the project, then propose instructions and skills. Nothing is kept until you pick it.")
        .with(field("prompt", "What they should get great at", Kind::Area).must().is(&format!("Make yourself the best at this, for this project: {}", crate::compose::lower(role))));
        self.open_sheet(sheet, tx);
    }

    /// The skills and instructions this computer has already, ticked to add.
    fn kit_here(&mut self, id: &str) {
        let Some(m) = self.member(id) else { return };
        let of = id.to_owned();
        let done = Then::new(move |a: &mut Self, r: Result<Value, String>| {
            let list = match r {
                Ok(v) => v.as_array().cloned().unwrap_or_default(),
                Err(e) => return a.say(e),
            };
            let Some(m) = a.member(&of) else { return };
            let kit = all(m, "kit");
            let fresh: Vec<Value> = list
                .into_iter()
                .filter(|x| !kit.iter().any(|k| s(k, "name") == s(x, "name") && s(k, "body") == s(x, "body")))
                .take(30)
                .collect();
            if fresh.is_empty() {
                return a.say("There's nothing more on this computer they don't know".to_owned());
            }
            let (own, files) = (of.clone(), fresh.clone());
            let mut sheet = Sheet::new("What's on this computer", "Add them", move |a, v| {
                let got: Vec<Value> = files
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| v.get(format!("k{i}")) == Some(&json!(true)))
                    .map(|(_, x)| {
                        let skill = s(x, "kind") == "skill";
                        json!({ "kind": if skill { "skill" } else { "rules" }, "name": s(x, "name"), "description": s(x, "description"), "body": s(x, "body"), "path": s(x, "path"), "on": true })
                    })
                    .collect();
                if !got.is_empty() {
                    a.join_kit(&own, got);
                }
            });
            for (i, x) in fresh.iter().enumerate() {
                let says = if s(x, "description").is_empty() { s(x, "from") } else { s(x, "description") };
                sheet = sheet.with(field(&format!("k{i}"), s(x, "name"), Kind::Switch).hint(says));
            }
            a.sheet = Some(sheet);
        });
        self.link.cmd("crew.kit", json!({ "cwd": s(m, "cwd") }), For::Then(done));
    }

    /// The files a job proposed: kept, or let go.
    pub fn settle_offer(&mut self, id: &str, offer: &str, take: bool) {
        let Some(m) = self.member(id) else { return };
        let Some(o) = all(m, "offers").iter().find(|o| s(o, "id") == offer).cloned() else { return };
        let files: Vec<Value> = all(&o, "files")
            .iter()
            .enumerate()
            .filter(|(i, _)| take && !self.untick.contains(&(offer.to_owned(), *i)))
            .map(|(_, f)| f.clone())
            .collect();
        let names: Vec<&str> = files.iter().map(|f| s(f, "name")).collect();
        let mut b = json!({ "offers": [{ "id": offer, "state": if take { "taken" } else { "dismissed" }, "names": names }] });
        if take && !files.is_empty() {
            let kit = joined(
                all(m, "kit"),
                files
                    .into_iter()
                    .map(|mut f| {
                        f["on"] = json!(true);
                        f
                    })
                    .collect(),
            );
            if kit.len() > KIT_MOST {
                self.say(format!("They can know {KIT_MOST} files at most. Untick some"));
                return;
            }
            b["kit"] = json!(kit);
        }
        b["id"] = json!(id);
        self.link.cmd("crew.update", b, For::CrewMoved);
    }

    /// What one proposed file says, before it's kept.
    pub fn read_offer(&mut self, f: &Value) {
        self.sheet = Some(Sheet::new(s(f, "name"), "", |_, _| {}).note(s(f, "description")).code(s(f, "body")));
    }

    /// What else starts them.
    pub fn add_wake(&mut self, id: &str, tx: &mut Tx) {
        let Some(m) = self.member(id) else { return };
        let have = wakes(m);
        let mut menu = PopupMenu::new();
        for (on, say) in EVENTS {
            if !have.iter().any(|w| s(w, "on") == on && w.get("match").is_none()) {
                menu = menu.item(PopupItem::new(on, say));
            }
        }
        let others: Vec<&Value> = self.crew.iter().filter(|x| s(x, "id") != id).collect();
        if !others.is_empty() {
            menu = menu.separator();
        }
        for x in others {
            menu = menu.item(PopupItem::new(format!("after-{}", s(x, "handle")), format!("After {} reports", s(x, "name"))));
        }
        let of = id.to_owned();
        tx.popup_menu(menu, "wake-add", move |a: &mut Self, picked, _| {
            let Some(p) = picked else { return };
            let w =
                p.strip_prefix("after-").map_or_else(|| json!({ "on": p }), |h| json!({ "on": "crew.reported", "match": { "member": h } }));
            a.change_member(&of, json!({ "wakes": more(&have, w) }));
        });
    }

    /// Who they can hand work to: others in the crew, or any agent.
    pub fn add_hand(&mut self, id: &str, tx: &mut Tx) {
        let Some(m) = self.member(id) else { return };
        let team = all(m, "team").to_vec();
        let mut menu = PopupMenu::new();
        let mut any = false;
        for x in self.crew.iter().filter(|x| s(x, "id") != id && !team.iter().any(|t| s(t, "crew") == s(x, "id"))) {
            any = true;
            menu = menu.item(PopupItem::new(format!("crew-{}", s(x, "id")), s(x, "name")));
        }
        if any {
            menu = menu.separator();
        }
        for a in &self.agents {
            let mut sub = PopupMenu::new();
            for (k, name) in &a.models {
                sub = sub.item(PopupItem::new(format!("run-{}|{k}", a.id), if k.is_empty() { "Its usual model" } else { name }));
            }
            menu =
                if a.models.is_empty() { menu.item(PopupItem::new(format!("run-{}|", a.id), &a.name)) } else { menu.submenu(&a.name, sub) };
        }
        let of = id.to_owned();
        tx.popup_menu(menu, "hand-add", move |a: &mut Self, picked, _| {
            let Some(p) = picked else { return };
            let one = if let Some(c) = p.strip_prefix("crew-") {
                let Some(x) = a.member(c) else { return };
                json!({ "crew": c, "name": s(x, "name"), "label": s(x, "name"), "role": s(x, "role"), "count": 1 })
            } else {
                let (g, m) = p.strip_prefix("run-").and_then(|r| r.split_once('|')).unwrap_or_default();
                json!({ "name": g, "agent": g, "model": m, "count": 1 })
            };
            a.change_member(&of, json!({ "team": more(&team, one) }));
        });
    }

    /// Who carries their job on when a usage limit stops it.
    pub fn add_fallback(&mut self, id: &str, tx: &mut Tx) {
        let Some(m) = self.member(id) else { return };
        let have = all(m, "fallbacks").to_vec();
        let mut menu = PopupMenu::new();
        for a in &self.agents {
            let mut sub = PopupMenu::new();
            for (k, name) in &a.models {
                sub = sub.item(PopupItem::new(format!("{}|{k}", a.id), if k.is_empty() { "Its usual model" } else { name }));
            }
            menu = if a.models.is_empty() { menu.item(PopupItem::new(format!("{}|", a.id), &a.name)) } else { menu.submenu(&a.name, sub) };
        }
        let of = id.to_owned();
        tx.popup_menu(menu, "fall-add", move |a: &mut Self, picked, _| {
            if let Some((g, m)) = picked.and_then(|p| p.split_once('|')) {
                let mut one = json!({ "agent": g });
                if !m.is_empty() {
                    one["model"] = json!(m);
                }
                a.change_member(&of, json!({ "fallbacks": more(&have, one) }));
            }
        });
    }

    pub fn add_folder(&mut self, id: &str, tx: &mut Tx) {
        let of = id.to_owned();
        self.folder("Another folder", tx, move |a, p| {
            if let Some(m) = a.member(&of) {
                let dirs = more(all(m, "dirs"), json!(p));
                a.change_member(&of, json!({ "dirs": dirs }));
            }
        });
    }

    /// One less of what a list of theirs holds.
    pub fn drop_from(&mut self, id: &str, what: &'static str, i: usize) {
        let Some(m) = self.member(id) else { return };
        let v = if what == "wakes" { less(&wakes(m), i) } else { less(all(m, what), i) };
        self.change_member(id, json!({ what: v }));
    }

    /// They look around now, without waiting for their time.
    pub fn check_in(&mut self, id: &str) {
        let name = self.member(id).map_or("They", |m| s(m, "name")).to_owned();
        let done = Then::new(move |a: &mut Self, r: Result<Value, String>| match r {
            Ok(v) if v.get("queued") == Some(&json!(true)) => a.say(format!("{name} is busy. It's next")),
            Ok(_) => a.say(format!("{name} is on it")),
            Err(e) => a.say(e),
        });
        self.link.cmd("crew.checkin", json!({ "id": id }), For::Then(done));
    }

    /// One member, or the whole crew, for someone else's wisp: a link, a file or its words.
    pub fn give_away(&mut self, ids: &[String], tx: &mut Tx) {
        let who: Vec<&Value> = self.crew.iter().filter(|m| ids.is_empty() || ids.iter().any(|i| i == s(m, "id"))).collect();
        let Some(first) = who.first() else { return };
        let title = if who.len() == 1 { format!("Share {}", s(first, "name")) } else { "Share your crew".to_owned() };
        let files: usize = who.iter().map(|m| all(m, "kit").len()).sum();
        let noted = who.iter().any(|m| !s(m, "notebook").trim().is_empty());
        let mates = who.len() == 1 && all(first, "team").iter().any(|t| !s(t, "crew").is_empty());
        let ids: Vec<String> = who.iter().map(|m| s(m, "id").to_owned()).collect();
        let kinds = [("link", "A link"), ("file", "A file"), ("words", "Its text")].map(|x| (x.0.to_owned(), x.1.to_owned())).to_vec();
        let mut sheet = Sheet::new(&title, "Share", move |a, v| a.hand_over(&ids, &v))
            .note("Their name, brief, schedule and agent go along. Their project, their log and their jobs stay here.")
            .with(field("as", "As", Kind::Pick(kinds)).is("link"));
        if files > 0 {
            sheet = sheet.with(field("kit", "Skills and instructions", Kind::Switch).hint(&count(files, "file")).on(true));
        }
        if noted {
            sheet = sheet.with(field("notebook", "Notebook", Kind::Switch).hint("What they learned about your code. Read it first"));
        }
        if mates {
            sheet = sheet.with(field("team", "Who they hand work to", Kind::Switch).hint("The other members come along"));
        }
        self.open_sheet(sheet, tx);
    }

    fn hand_over(&mut self, ids: &[String], v: &Value) {
        let on = |k: &str| v.get(k) == Some(&json!(true));
        let mut a = json!({ "ids": ids, "kit": on("kit"), "notebook": on("notebook"), "team": on("team") });
        let how = s(v, "as").to_owned();
        if let Some(x) = &mut self.sheet {
            x.busy = true;
        }
        if how != "link" {
            a["gist"] = json!(false);
        } else if let Some(o) = a.as_object_mut() {
            o.remove("gist");
        }
        let cmd = if how == "link" { "crew.share" } else { "crew.export" };
        let done = Then::new(move |me: &mut Self, r: Result<Value, String>| match r {
            Ok(v) => {
                me.sheet = None;
                match how.as_str() {
                    "link" => {
                        me.clip = Some(s(&v, "url").to_owned());
                        me.say("Link copied. They paste it under Add a member".to_owned());
                    }
                    "words" => {
                        me.clip = Some(s(&v, "text").to_owned());
                        me.say("Copied. They paste it under Add a member".to_owned());
                    }
                    _ => me.to_save = Some((s(&v, "file").to_owned(), s(&v, "text").to_owned())),
                }
            }
            Err(e) => {
                if let Some(x) = &mut me.sheet {
                    (x.busy, x.bad) = (false, e);
                }
            }
        });
        self.link.cmd(cmd, a, For::Then(done));
    }

    /// Members someone shared: a link or the file's words, looked at before anyone joins.
    pub fn shared_with_you(&mut self, tx: &mut Tx) {
        let sheet = Sheet::new("Someone shared with you", "Look at it", |a, v| a.look_in(s(&v, "from"), s(&v, "password")))
            .with(field("from", "", Kind::Area).must().hint("The link they sent, or what's in the file"));
        self.open_sheet(sheet, tx);
        // a file is as good as its words
        if let Some(x) = &mut self.sheet {
            x.also = Some(("Open a file…".to_owned(), std::rc::Rc::new(|a: &mut Self| a.wants_file = true)));
        }
    }

    pub fn took_file(&mut self, tx: &mut Tx) {
        crate::pick::files(tx, FileDialogOptions::default(), |a, l, _| {
            a.words_of(l, |a, l| {
                if let Some((_, w)) = l.first() {
                    a.look_in(w, "");
                }
            });
        });
    }

    pub(crate) fn look_in(&mut self, from: &str, password: &str) {
        let from = from.trim().to_owned();
        let mut a = if is_link(&from) { json!({ "url": from }) } else { json!({ "text": from }) };
        if !password.is_empty() {
            a["password"] = json!(password);
        }
        let real = a.clone();
        a["dryRun"] = json!(true);
        if let Some(x) = &mut self.sheet {
            x.busy = true;
        }
        let done = Then::new(move |me: &mut Self, r: Result<Value, String>| match r {
            Ok(v) if s(&v, "locked") == "password" => {
                let mut sheet = Sheet::new("It has a password", "Open it", |a, v| a.look_in(s(&v, "from"), s(&v, "password")))
                    .note("Ask whoever shared it.")
                    .with(field("from", "Link", Kind::Line).must().is(s(&real, "url")))
                    .with(field("password", "Password", Kind::Secret).must());
                if v.get("wrong") == Some(&json!(true)) {
                    "That password doesn't open it".clone_into(&mut sheet.bad);
                }
                me.sheet = Some(sheet);
            }
            Ok(v) => me.sheet = Some(me.who_joins(&v, real.clone())),
            Err(e) => match &mut me.sheet {
                Some(x) => (x.busy, x.bad) = (false, e),
                None => me.say(e),
            },
        });
        self.link.cmd("crew.import", a, For::Then(done));
    }

    /// Who came, each to take or leave.
    fn who_joins(&self, v: &Value, from: Value) -> Sheet {
        let list = all(v, "members").to_vec();
        let who = list.clone();
        let mut sheet = Sheet::new(if list.len() == 1 { "Add them to your crew" } else { "Who joins your crew" }, "Add", move |a, v| {
            let mut choices = json!({});
            let mut n = 0;
            for (i, m) in who.iter().enumerate() {
                let on = v.get(format!("on{i}")).is_none_or(|x| x == &json!(true));
                n += usize::from(on);
                choices[s(m, "key")] = json!({ "name": s(&v, &format!("name{i}")), "cwd": s(&v, &format!("cwd{i}")), "skip": !on });
            }
            if n == 0 {
                if let Some(x) = &mut a.sheet {
                    "Pick one at least".clone_into(&mut x.bad);
                }
                return;
            }
            let mut b = from.clone();
            b["choices"] = choices;
            a.act("crew.import", b, "They're in your crew, paused until you resume them", &[]);
        })
        .note("They start paused. Read their brief, then resume them.");
        let many = list.len() > 1;
        for (i, m) in list.iter().enumerate() {
            if many {
                sheet = sheet
                    .with(field(&format!("on{i}"), s(m, "name"), Kind::Switch).hint(s(m, "role")).on(m.get("skip") != Some(&json!(true))));
            }
            let own = format!("on{i}");
            let when = |f: Field| if many { f.when(&own, &["true"]) } else { f };
            sheet = sheet.with(when(field(&format!("name{i}"), "Name", Kind::Line).must().is(s(m, "name")).hint(s(m, "role"))));
            sheet =
                sheet.with(when(field(&format!("cwd{i}"), "Project", Kind::Pick(self.folders("No project", s(m, "cwd")))).is(s(m, "cwd"))));
        }
        sheet
    }

    /// Their face, to make over.
    pub fn open_face(&mut self, id: &str) {
        let Some(m) = self.member(id) else { return };
        let code = spirit::code(s(m, "avatar"), s(m, "name"));
        self.making = Some((id.to_owned(), code));
        self.card = Some(crate::ui::Card::Face);
    }

    /// One part of the face on the card changed: the `i`th word of its code.
    pub fn set_face(&mut self, i: usize, to: &str) {
        if let Some((_, code)) = &mut self.making {
            *code = spirit::with(code, i, to);
        }
    }

    pub fn keep_face(&mut self) {
        if let Some((id, code)) = self.making.take() {
            self.card = None;
            self.change_member(&id, json!({ "avatar": code }));
        }
    }

    pub fn read_record(&mut self) {
        self.read("record", "crew.stats", json!({ "days": self.record_days }));
    }

    pub fn save_words(name: String, words: String, tx: &mut Tx) {
        Self::save_as(name, tx, move |a, keep| keep(a, words.into_bytes()));
    }

    /// Where a member is: their page.
    pub fn after_crew(&mut self, cmd: &str, v: &Value) {
        match cmd {
            "crew.create" | "crew.adopt" => {
                let id =
                    [s(v, "id"), v.pointer("/member/id").and_then(Value::as_str).unwrap_or_default()].into_iter().find(|x| !x.is_empty());
                let id = id.unwrap_or_default().to_owned();
                self.link.cmd("crew.list", json!({}), For::Crew);
                if !id.is_empty() {
                    self.go(Page::Member(id));
                }
            }
            "crew.update" | "crew.import" | "crew.assign" => self.link.cmd("crew.list", json!({}), For::Crew),
            _ => {}
        }
    }
}

/// When, as it's said: the form shows words, and takes them.
fn said_when(cron: &str) -> String {
    if cron.is_empty() { String::new() } else { crate::crew::cron_said(cron) }
}

/// "1 file", "3 files".
#[must_use]
pub fn count(n: usize, one: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") }
}

fn is_link(t: &str) -> bool {
    !t.contains(char::is_whitespace) && ["https://", "http://", "gist:", "wisp://open/", "grid://"].iter().any(|p| t.starts_with(p))
}

#[cfg(test)]
mod tests {
    use super::{free_name, is_link, joined, kit_file, less, more, wake_said, wakes};
    use serde_json::json;

    #[test]
    fn a_new_member_never_takes_a_name_that_is_there() {
        let crew = [json!({ "name": "vera" }), json!({ "name": "Vera 2" })];
        assert_eq!(free_name("Vera", &crew), "Vera 3");
        assert_eq!(free_name("Echo", &crew), "Echo");
    }

    #[test]
    fn a_skill_is_known_by_its_top_and_the_rest_is_instructions() {
        let k = kit_file("SKILL.md", "---\nname: Release Notes\ndescription: \"Writing notes\"\n---\n\n1. Read");
        assert_eq!(k, json!({ "kind": "skill", "name": "release-notes", "description": "Writing notes", "body": "1. Read", "on": true }));
        assert_eq!(kit_file("AGENTS.md", " Run tests\n"), json!({ "kind": "rules", "name": "AGENTS.md", "body": "Run tests", "on": true }));
        assert_eq!(kit_file("skill.md", "go")["description"], "Use for skill.");
    }

    #[test]
    fn markdown_dropped_on_a_member_is_what_they_know_and_nothing_else_is() {
        let at = std::env::temp_dir().join(format!("wisp-kit-{}", std::process::id()));
        std::fs::create_dir_all(&at).unwrap();
        let (md, png) = (at.join("AGENTS.md"), at.join("a.png"));
        std::fs::write(&md, "Run tests").unwrap();
        std::fs::write(&png, "x").unwrap();
        let kit = super::kit_of(std::slice::from_ref(&md)).unwrap();
        assert_eq!((kit.len(), kit[0]["name"].as_str(), kit[0]["body"].as_str()), (1, Some("AGENTS.md"), Some("Run tests")));
        assert!(super::kit_of(&[md, png]).is_none() && super::kit_of(&[]).is_none());
        std::fs::remove_dir_all(&at).unwrap();
    }

    #[test]
    fn a_file_of_the_same_name_is_written_over_and_keeps_its_id() {
        let kit = [json!({ "id": "a", "kind": "rules", "name": "AGENTS.md", "body": "old" })];
        let v = joined(&kit, vec![json!({ "kind": "rules", "name": "agents.md", "body": "new" }), json!({ "kind": "skill", "name": "x" })]);
        assert_eq!(v, [json!({ "id": "a", "kind": "rules", "name": "agents.md", "body": "new" }), json!({ "kind": "skill", "name": "x" })]);
    }

    #[test]
    fn what_starts_them_is_said_and_read_from_an_older_row() {
        assert_eq!(wakes(&json!({ "on": ["ci"], "wakes": [] })), [json!({ "on": "ci.failed" })]);
        assert_eq!(wake_said(&json!({ "on": "ci.failed" })), "When CI fails");
        assert_eq!(wake_said(&json!({ "on": "crew.reported", "match": { "member": "docs" } })), "After docs reports");
        assert_eq!(wake_said(&json!({ "on": "pr.review_requested" })), "When a review is asked of you");
        assert_eq!(wake_said(&json!({ "on": "grid.went_away" })), "grid went away");
    }

    #[test]
    fn lists_gain_one_once_and_lose_one() {
        let l = [json!(1), json!(2)];
        assert_eq!(more(&l, json!(2)), json!([1, 2]));
        assert_eq!(more(&l, json!(3)), json!([1, 2, 3]));
        assert_eq!(less(&l, 0), json!([2]));
        assert!(is_link("https://g.dev/s/x") && !is_link("wispCrew: 1\nmembers: https://") && is_link("gist:3f"));
    }
}
