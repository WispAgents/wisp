//! Search (⌘K): the places of the app and every task you have, as you type; the words inside tasks come from the wisp.

use rune::{TextEdit, Tx};
use serde_json::{Value, json};
use wisp_view::model::s;

use crate::link::For;
use crate::state::{App, Page};

const SHOWN: usize = 14;
const MOST: usize = 40;

#[derive(Debug, Default)]
pub struct Find {
    pub q: TextEdit,
    pub at: usize,
    pub hits: Vec<Hit>,
    /// only projects, to start in one
    pub projects: bool,
    /// what the wisp found in the tasks' words, for the last question it was asked
    said: Vec<Hit>,
    /// the tasks behind the file, pull request or commit that's typed
    made: Vec<Hit>,
}

/// Where a line takes you, or what it does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum To {
    Page(Page),
    /// something about the open task, as its menu says it
    Task(&'static str),
    Does(&'static str),
    /// a new task in this project
    Project(String),
    /// something of My Stuff
    Thing(String),
    /// what you saved to run again: a prompt, a workflow, a factory
    Recipe(String),
    Flow(String),
    /// what starts by itself
    Trigger(String),
    Factory(String),
    /// something a plugin lets you start
    Act(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub to: To,
    pub title: String,
    pub under: String,
}

const PLACES: [(&str, Page); 11] = [
    ("New task", Page::New),
    ("Calls", Page::Calls),
    ("Crew", Page::Crew),
    ("Automations", Page::Scheduled),
    ("Recipes", Page::Scheduled),
    ("Workflows", Page::Scheduled),
    ("For later", Page::Later),
    ("My Stuff", Page::Stuff),
    ("Pad", Page::Pad),
    ("Settled", Page::Settled),
    ("Settings", Page::Settings(crate::settings::Part::General)),
];

/// What can be done from anywhere: its name, what does it, and other words people look for it by.
const DOES: [(&str, &str, &str); 20] = [
    ("Light", "light", "theme look appearance white day"),
    ("Dark", "dark", "theme look appearance black night"),
    ("Light or dark, as the system", "system", "theme look appearance auto"),
    ("Change wisp", "change", "customize customise theme look plugin ask colours own make yours"),
    ("Load your init.js", "init", "reload vimrc config script plugin customize setup own"),
    ("Show or hide the list", "side", "sidebar left collapse expand toggle"),
    ("Show or hide Activity", "activity", "overview outputs pictures servers goal helpers where"),
    ("Show or hide the panel", "panel", "right review shell preview notes toggle"),
    ("New side discussion", "new-side", "ask btw talk chat question beside"),
    ("New shell", "new-shell", "terminal tab console add another"),
    ("New preview", "new-preview", "page tab browser server add another"),
    ("Add a project", "project", "new folder repo repository directory"),
    ("Add someone to the crew", "member", "new agent teammate"),
    ("Keep something", "stuff", "add my stuff file link picture"),
    ("Make a small app", "app", "add my stuff build"),
    ("Start from an issue", "issue", "github linear ticket"),
    ("Share the crew, or take one in", "crew-file", "import export team link"),
    ("All the keys", "keys", "shortcuts hotkeys keyboard help"),
    ("Tell us what went wrong", "tell", "feedback bug report broken crash idea"),
    ("Copy details for a report", "details", "diagnostics debug version log state"),
];

/// The open task's own, by the ids of its menu.
const TASK: [(&str, &str, &str); 17] = [
    ("Settle", "settle", "done finish close archive"),
    ("Bring it back", "back", "reopen unsettle"),
    ("Stop", "stop", "cancel interrupt"),
    ("Rename", "rename", "title name"),
    ("Pin or unpin", "pin", "top keep"),
    ("Mark unread", "unread", "later"),
    ("Find in it", "find", "search words"),
    ("Review its changes", "changes", "diff files code pull request ship"),
    ("Shell", "shell", "terminal command line"),
    ("Preview", "preview", "app page design browser phone simulator"),
    ("Notes", "notes", "goal todo plan summary"),
    ("Resources", "used", "memory cpu processor disk context tokens usage processes running stop"),
    ("Run it again", "again", "retry repeat"),
    ("Fork", "fork", "copy branch duplicate"),
    ("Hand it on", "hand", "another agent switch continue"),
    ("Make its conversation shorter", "compact", "compact context tokens"),
    ("Copy its link", "copy-link", "share url address"),
];

/// Every letter typed, in order, somewhere in it: `fxsy` finds "Fix the sync".
fn scattered(q: &str, title: &str) -> bool {
    let mut at = title.chars().flat_map(char::to_lowercase);
    q.len() > 1 && q.chars().filter(|c| !c.is_whitespace()).all(|c| at.any(|t| t == c))
}

/// Every word typed is somewhere in it, whatever the case.
pub fn has(words: &[String], title: &str) -> bool {
    let t = title.to_lowercase();
    words.iter().all(|w| t.contains(w.as_str()))
}

impl App {
    pub fn open_find(&mut self, tx: &mut Tx) {
        self.find = Some(Find::default());
        self.pop = None;
        self.drawer = false;
        self.ask_saved();
        self.look_up();
        tx.focus_when_shown("find-in", true);
    }

    /// Your projects, the last used first: the one you pick is where the next task starts.
    pub fn open_projects(&mut self, tx: &mut Tx) {
        self.open_find(tx);
        if let Some(f) = &mut self.find {
            f.projects = true;
        }
        self.look_up();
    }

    fn find_project(&self, words: &[String]) -> Vec<Hit> {
        let used = |id: &str| self.tasks.rows.values().filter(|t| self.project(t) == id).map(wisp_view::model::updated).max().unwrap_or(0);
        let mut all: Vec<(i64, Hit)> = self
            .projects()
            .list
            .iter()
            .filter(|p| has(words, &p.id))
            .map(|p| (used(&p.id), Hit { to: To::Project(p.id.clone()), title: p.id.clone(), under: p.path.clone() }))
            .collect();
        all.sort_by_key(|x| std::cmp::Reverse(x.0));
        all.into_iter().map(|x| x.1).collect()
    }

    /// The list for what's typed now: pages and people, tasks, what can be done, then what was said in older tasks.
    pub fn look_up(&mut self) {
        let Some(f) = &self.find else { return };
        let typed = f.q.text.to_lowercase();
        let words: Vec<String> = typed.split_whitespace().map(str::to_owned).collect();
        if f.projects {
            let hits = self.find_project(&words);
            if let Some(f) = &mut self.find {
                (f.at, f.hits) = (f.at.min(hits.len().saturating_sub(1)), hits);
            }
            return;
        }
        let mut hits: Vec<Hit> = Vec::new();
        let hit = |to: To, title: &str, under: &str| Hit { to, title: title.to_owned(), under: under.to_owned() };
        if !words.is_empty() {
            hits.extend(
                PLACES
                    .iter()
                    .filter(|(n, p)| has(&words, n) && (*p != Page::Calls || self.calls()))
                    .map(|(n, p)| hit(To::Page(p.clone()), n, "")),
            );
            let people = self.crew.iter().filter(|m| has(&words, s(m, "name")));
            hits.extend(people.map(|m| hit(To::Page(Page::Member(s(m, "id").to_owned())), s(m, "name"), s(m, "role"))));
        }
        let room = if words.is_empty() { SHOWN } else { 8 };
        let saved = if words.is_empty() { Vec::new() } else { self.saved_by(&words) };
        // the thing itself, before what it once ran
        let (named, saved): (Vec<Hit>, Vec<Hit>) = saved.into_iter().partition(|h| h.title.to_lowercase().starts_with(typed.trim()));
        hits.extend(named);
        hits.extend(self.tasks_by(room, &typed, |t| words.iter().all(|w| self.about(t, w))));
        if !words.is_empty() {
            hits.extend(self.done_by(&words));
        }
        hits.extend(saved);
        for h in f.made.iter().chain(&f.said) {
            if !words.is_empty() && !hits.iter().any(|x| x.to == h.to) {
                hits.push(h.clone());
            }
        }
        // a few letters of its name find a task when nothing else does
        if hits.is_empty() {
            hits = self.tasks_by(room, &typed, |t| scattered(&typed, s(t, "title")));
        }
        // no task yet: what a new wisp can start with
        if hits.is_empty() && words.is_empty() {
            hits.push(hit(To::Page(Page::New), "New task", ""));
            let first = ["project", "member", "app", "keys"];
            hits.extend(first.iter().filter_map(|w| DOES.iter().find(|x| x.1 == *w)).map(|x| hit(To::Does(x.1), x.0, "")));
        }
        hits.truncate(MOST);
        if let Some(f) = &mut self.find {
            f.at = f.at.min(hits.len().saturating_sub(1));
            f.hits = hits;
        }
    }

    /// `#topic` is what it's about; any other word is in its title or names its project.
    fn about(&self, t: &Value, w: &str) -> bool {
        if let Some(tag) = w.strip_prefix('#') {
            return crate::member::all(t, "tags").iter().filter_map(Value::as_str).any(|x| x.to_lowercase().starts_with(tag));
        }
        let within = |x: &str| x.to_lowercase().contains(w);
        // the whole name of an agent: every task it did
        let by = || s(t, "agent") == w || self.named(s(t, "agent"), "").0.to_lowercase() == w;
        within(s(t, "title"))
            || by()
            || w.len() > 2 && (within(&self.project(t)) || crate::ui::home::failure(self, t).is_some_and(|x| within(&x)))
    }

    /// The tasks that fit: the one called that, then those that start with it, a task before its helpers, the last touched
    /// first.
    fn tasks_by(&self, room: usize, typed: &str, fits: impl Fn(&Value) -> bool) -> Vec<Hit> {
        let typed = typed.trim();
        // a job's steps and helpers are under it until you look for one
        let rows = self.tasks.rows.iter().filter(|(_, t)| (!typed.is_empty() || s(t, "parentId").is_empty()) && fits(t));
        let rank = |t: &Value| {
            let name = s(t, "title").to_lowercase();
            let near = if name == typed { 0 } else { 1 + u8::from(typed.is_empty() || !name.starts_with(typed)) };
            (near, !typed.is_empty() && !s(t, "parentId").is_empty(), std::cmp::Reverse(wisp_view::model::updated(t)))
        };
        let mut found: Vec<(&String, &Value)> = rows.collect();
        found.sort_by_cached_key(|x| rank(x.1));
        let one = |(id, t): (&String, &Value)| {
            // found by why it failed: that's what to show
            let why = crate::ui::home::failure(self, t)
                .filter(|x| typed.split_whitespace().any(|w| x.to_lowercase().contains(w) && !s(t, "title").to_lowercase().contains(w)));
            Hit {
                to: To::Page(Page::Task(id.clone())),
                title: crate::plain::step(s(t, "title")).unwrap_or_else(|| s(t, "title").to_owned()),
                under: why.unwrap_or_else(|| self.project(t)),
            }
        };
        found.into_iter().take(room).map(one).collect()
    }

    /// What can be done by those words: with the open task, in a project, in Settings, with what's kept, anywhere.
    fn done_by(&self, words: &[String]) -> Vec<Hit> {
        let hit = |to: To, title: &str, under: &str| Hit { to, title: title.to_owned(), under: under.to_owned() };
        let by = |name: &str, more: &str| has(words, &format!("{name} {more}"));
        let mut out = Vec::new();
        if let Page::Task(id) = &self.page
            && let Some(t) = self.task(id)
        {
            let works = matches!(s(t, "state"), "running" | "waiting");
            let gone = matches!(s(t, "state"), "done" | "archived");
            let can = |what: &str| match what {
                "stop" => works,
                "settle" => !gone && !works,
                "back" => gone,
                "again" | "hand" | "compact" => !works,
                _ => true,
            };
            out.extend(TASK.iter().filter(|x| can(x.1) && by(x.0, x.2)).map(|x| hit(To::Task(x.1), x.0, "This task")));
        }
        out.extend(
            self.projects()
                .list
                .iter()
                .filter(|p| by(&p.id, "project"))
                .map(|p| hit(To::Project(p.id.clone()), &p.id, "New task in this project")),
        );
        let kept = self.tasks.projects.list.iter().filter(|p| !p.path.is_empty() && by(&p.id, "history what agents did in the saved repo"));
        out.extend(kept.map(|p| hit(To::Page(Page::Repo(p.id.clone())), &format!("What agents did in {}", p.id), "Saved in its repo")));
        let open = matches!(self.page, Page::Task(_));
        let acts = self.acts().into_iter().filter(|a| (open || !a.task) && by(&a.title, &format!("{} {}", a.words, a.from)));
        out.extend(acts.map(|a| hit(To::Act(a.id), &a.title, &a.from)));
        out.extend(DOES.iter().filter(|x| by(x.0, x.2)).map(|x| hit(To::Does(x.1), x.0, "")));
        let parts = crate::settings::PARTS.iter().flat_map(|g| g.iter());
        out.extend(parts.filter(|(_, n)| by(n, "settings")).map(|(p, n)| hit(To::Page(Page::Settings(*p)), n, "Settings")));
        let kept = self.things().into_iter().filter(|x| by(s(x, "title"), "")).take(5);
        out.extend(kept.map(|x| hit(To::Thing(s(x, "id").to_owned()), s(x, "title"), "My Stuff")));
        out
    }

    /// The words changed: this computer's own list at once, and the wisp's search of what was said in tasks.
    pub fn typed(&mut self) {
        let Some(f) = &mut self.find else { return };
        f.at = 0;
        f.said.clear();
        f.made.clear();
        let q = f.q.text.trim().to_owned();
        if f.projects {
            return self.look_up();
        }
        if q.len() > 1 {
            self.link.cmd("runtime.search", json!({ "q": q }), For::Found(q.clone()));
        }
        self.who_changed(&q);
        self.look_up();
    }

    /// More for what's typed, unless it isn't typed any more.
    pub fn also_found(&mut self, q: &str, hits: Vec<Hit>) {
        let Some(f) = self.find.as_mut().filter(|f| f.q.text.trim() == q) else { return };
        for h in hits {
            if !f.made.iter().any(|x| x.to == h.to) {
                f.made.push(h);
            }
        }
        self.look_up();
    }

    pub fn found(&mut self, q: &str, r: &Value) {
        let Some(f) = self.find.as_mut().filter(|f| f.q.text.trim() == q) else { return };
        let list = r.as_array().or_else(|| r.get("hits").and_then(Value::as_array));
        f.said = list
            .into_iter()
            .flatten()
            .map(|h| Hit {
                to: To::Page(Page::Task(s(h, "id").to_owned())),
                title: crate::plain::step(s(h, "title")).unwrap_or_else(|| s(h, "title").to_owned()),
                under: around(s(h, "snippet"), q),
            })
            .collect();
        self.look_up();
    }

    pub fn move_find(&mut self, by: isize, tx: &mut Tx) {
        if let Some(f) = self.find.as_mut().filter(|f| !f.hits.is_empty()) {
            let n = f.hits.len().cast_signed();
            f.at = (f.at.cast_signed() + by).rem_euclid(n).cast_unsigned();
            tx.scroll_into_view(format!("hit-{}", f.at));
        }
    }

    /// The task found opens side by side with the one you're in. False: it isn't a task, or they don't stand so.
    pub fn find_beside(&mut self, i: usize) -> bool {
        let hit = self.find.as_ref().and_then(|f| f.hits.get(i)).filter(|_| self.tiles_on());
        let Some(To::Page(Page::Task(id))) = hit.map(|h| h.to.clone()) else { return false };
        self.find = None;
        self.open_tile(&id);
        true
    }

    pub fn pick_find(&mut self, i: usize, tx: &mut Tx) {
        let Some(to) = self.find.as_ref().and_then(|f| f.hits.get(i)).map(|h| h.to.clone()) else { return };
        self.find = None;
        match to {
            To::Page(p) => {
                let new = p == Page::New;
                self.go(p);
                if new {
                    tx.focus("prompt", false);
                }
            }
            To::Task(what) => {
                if let Page::Task(id) = self.page.clone() {
                    self.task_do(&id, what, tx);
                }
            }
            To::Project(name) => self.new_in(&name, tx),
            To::Thing(id) => {
                self.go(Page::Stuff);
                self.open_thing(&id);
            }
            To::Recipe(name) => self.run_recipe(&name, tx),
            To::Flow(name) => self.run_flow(&name, tx),
            To::Trigger(name) => {
                self.go(Page::Scheduled);
                self.change_trigger(&name, tx);
            }
            To::Factory(name) => self.run_factory(&name, tx),
            To::Does(what) => self.does(what, tx),
            To::Act(id) => self.start_act(&id, None),
        }
    }

    /// What a report needs to be looked into: nothing of what you work on.
    fn details(&self, version: &str) -> String {
        let n = |f: &dyn Fn(&Value) -> bool| self.tasks.rows.values().filter(|t| f(t)).count();
        let agents: Vec<&str> = self.agents.iter().map(|a| a.id.as_str()).collect();
        format!(
            "App {} on {} {}\nwisp {}, {:?}\n{} tasks, {} working\n{} other computers\nAgents: {}",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            version,
            self.conn,
            n(&|_| true),
            n(&|t| s(t, "state") == "running"),
            self.machines.len(),
            agents.join(", "),
        )
    }

    fn does(&mut self, what: &str, tx: &mut Tx) {
        match what {
            "light" | "dark" | "system" => {
                self.dark = (what != "system").then_some(what == "dark");
                self.keep();
            }
            "change" => {
                self.ask_change();
                tx.focus("prompt", false);
            }
            "init" => {
                let done = crate::link::Then::new(|me: &mut Self, r: Result<Value, String>| {
                    me.say(match r {
                        Ok(v) if v.get("created") == Some(&Value::Bool(true)) => {
                            format!("Made {}: change it, then load it again", s(&v, "path"))
                        }
                        Ok(_) => "Your init.js is loaded".to_owned(),
                        Err(why) => format!("init.js: {why}"),
                    });
                });
                self.link.cmd("plugins.init", json!({}), For::Then(done));
            }
            "side" => self.toggle_side(),
            "activity" if matches!(self.page, Page::Task(_)) => self.toggle_activity(),
            "panel" if matches!(self.page, Page::Task(_)) => self.toggle_panel(),
            "new-side" if matches!(self.page, Page::Task(_)) => self.new_side(tx),
            "new-shell" if matches!(self.page, Page::Task(_)) => {
                self.open_more(crate::panel::Tab::Shell);
                tx.focus_when_shown(self.screen_key(), false);
            }
            "new-preview" if matches!(self.page, Page::Task(_)) && crate::web::APPS => self.open_more(crate::panel::Tab::Preview),
            "project" => self.new_project(tx),
            "member" => self.new_member(&Value::Null, None, tx),
            "stuff" => {
                self.go(Page::Stuff);
                self.add_stuff(tx);
            }
            "issue" => {
                self.go(Page::New);
                self.open_pop(crate::state::Pop::Issue, tx);
            }
            "crew-file" => self.go(Page::Crew),
            "keys" => self.ask = Some(crate::menus::Ask::Keys),
            "tell" => self.feedback(true, tx),
            "details" => {
                let done = crate::link::Then::new(|me: &mut Self, r: Result<Value, String>| {
                    let version = r.map_or_else(|_| "unknown".to_owned(), |v| s(&v, "current").to_owned());
                    me.clip = Some(me.details(&version));
                    me.say("Copied the details".to_owned());
                });
                self.link.cmd("update.view", json!({}), For::Then(done));
            }
            "app" => {
                self.go(Page::Stuff);
                self.make_app(tx);
            }
            _ => {}
        }
    }
}

/// The words that were found, near the start of the line that says why a task is in the list.
/// `[words](address)` as its words.
fn unlinked(x: &str) -> String {
    let mut out = String::with_capacity(x.len());
    let mut rest = x;
    while let Some(i) = rest.find("](") {
        let Some(open) = rest[..i].rfind('[') else { break };
        out.push_str(&rest[..open]);
        out.push_str(&rest[open + 1..i]);
        let Some(end) = rest[i..].find(')') else {
            // cut off inside its address: nothing after it is words
            let past = rest[i..].find(char::is_whitespace).map_or("", |n| &rest[i + n..]);
            return out + past;
        };
        rest = &rest[i + end + 1..];
    }
    out + rest
}

fn around(x: &str, q: &str) -> String {
    let x = &unlinked(x);
    let words: Vec<String> = q.to_lowercase().split_whitespace().map(str::to_owned).collect();
    let hit = |l: &str| words.iter().filter_map(|w| l.to_lowercase().find(w)).min();
    // found in a block an answer holds: the words, not how they're written down
    let x = if x.contains("\": ") { x.split('"').find(|p| hit(p).is_some()).unwrap_or(x) } else { x };
    let Some((line, at)) = x.lines().find_map(|l| Some((l, hit(l)?))) else { return crate::ui::home::first_line(x) };
    let said = |x: &str| crate::ui::home::first_line(x);
    let before = line.get(..at).map_or(0, |b| b.chars().count());
    if before < 40 {
        return said(line);
    }
    let from: String = line.chars().skip(before - 24).collect();
    format!("…{}", from.split_once(' ').map_or(from.as_str(), |x| x.1))
}

#[cfg(test)]
mod tests {
    use super::{Find, To, has, scattered};
    use crate::link::{Link, News};
    use crate::state::{App, Page};
    use serde_json::json;
    use wisp_protocol::Row;

    #[test]
    fn a_link_in_what_was_found_is_its_words() {
        assert_eq!(super::unlinked("see [the plan](https://a.dev/x) and [b](c)."), "see the plan and b.");
        assert_eq!(super::unlinked("a](b [c"), "a](b [c");
        assert_eq!(super::unlinked("from [the proxy header](htt\u{2026}"), "from the proxy header");
    }

    #[test]
    fn it_finds_places_and_tasks_by_any_of_their_words() {
        let mut a = App::with(Link::offline());
        let row = |id: &str, title: &str, state: &str| Row {
            e: "session".into(),
            id: id.into(),
            v: json!({ "id": id, "title": title, "state": state }),
        };
        a.hear(vec![News::Snapshot(
            "list".into(),
            vec![row("t", "Fix the flaky sync test", "done"), row("u", "Write the guide", "review")],
        )]);
        a.find = Some(Find { q: rune::TextEdit::new("TEST fix"), ..Find::default() });
        a.look_up();
        let f = a.find.as_ref().unwrap();
        assert_eq!(f.hits.iter().map(|h| &h.to).collect::<Vec<_>>(), [&To::Page(Page::Task("t".into()))], "a settled one too");
        a.found("TEST fix", &json!([{ "id": "z", "title": "Older", "snippet": "the fix for that test" }, { "id": "t", "title": "Fix" }]));
        assert_eq!(a.find.as_ref().unwrap().hits.len(), 2, "one the wisp found too, and none twice");
        a.found("something else", &json!([{ "id": "y", "title": "Late" }]));
        assert_eq!(a.find.as_ref().unwrap().hits.len(), 2, "an answer to an older question is dropped");
        a.find.as_mut().unwrap().q = rune::TextEdit::new("sett");
        a.look_up();
        assert!(a.find.as_ref().unwrap().hits.iter().any(|h| matches!(h.to, To::Page(Page::Settings(_)))));
        assert!(has(&[], "anything"));
        // the whole name of an agent finds what it did
        a.hear(vec![News::Snapshot(
            "list".into(),
            vec![Row {
                e: "session".into(),
                id: "c".into(),
                v: json!({ "id": "c", "title": "Tidy", "agent": "codex", "state": "review" }),
            }],
        )]);
        for (q, there) in [("codex", true), ("code", false)] {
            a.find.as_mut().unwrap().q = rune::TextEdit::new(q);
            a.look_up();
            assert_eq!(a.find.as_ref().unwrap().hits.iter().any(|h| h.to == To::Page(Page::Task("c".into()))), there, "{q}");
        }
        a.hear(vec![News::Snapshot(
            "list".into(),
            vec![row("t", "Fix the flaky sync test", "done"), row("u", "Write the guide", "review")],
        )]);
        assert!(scattered("flsy", "Fix the flaky sync test") && !scattered("zq", "Fix the flaky sync test"));
        // the open task's own, and only what it can do now
        a.page = Page::Task("u".into());
        a.find = Some(Find { q: rune::TextEdit::new("finish"), ..Find::default() });
        a.look_up();
        assert_eq!(a.find.as_ref().unwrap().hits.iter().map(|h| &h.to).collect::<Vec<_>>(), [&To::Task("settle")]);
        a.find.as_mut().unwrap().q = rune::TextEdit::new("theme");
        a.look_up();
        assert_eq!(a.find.as_ref().unwrap().hits.len(), 4);
    }
}
