//! Automations: everything that starts by itself or at a press. What's coming up, the triggers, the recipes, the
//! workflows and the factories, each a line with what you can do with it.

use rune::{El, PopupItem, PopupMenu, Tx, col, el};
use serde_json::{Value, json};
use wisp_view::model::s;

use super::desk::{act, line, part};
use super::{Look, button, column, header, icon_button};
use crate::autos::{APP, GITHUB, KINDS, TIME, WISP, asks, filters_of, flat, key_of, kind_of, prompt_of, recipe_key, said, slug, spec_of};
use crate::desk::{Field, Kind, Sheet, field};
use crate::find::{Hit, To};
use crate::icons;
use crate::settings::capital;
use crate::state::{App, Page, now_ms};

const TRIGGERS: &str = "triggers";
const RECIPES: &str = "recipes";
const FLOWS: &str = "flows";
const FACTORIES: &str = "factories";
const HOOKS: &str = "automations.webhookTriggers";
/// the addresses made for triggers on the grid
const CALLED: &str = "hooks";
const TOPIC: &str = "plugin:wisp.automations:tasks";

type Pairs = Vec<(String, String)>;

fn pairs(l: &[(&str, &str)]) -> Pairs {
    l.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect()
}

fn rows<'a>(app: &'a App, key: &str) -> impl Iterator<Item = &'a Value> + use<'a> {
    app.got(key).as_array().into_iter().flatten()
}

/// What a recipe asks for each time, in its first words and in what it says after.
pub fn blanks(r: &Value) -> Vec<String> {
    let steps = r.get("steps").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
    let mut out: Vec<String> = Vec::new();
    for p in std::iter::once(s(r, "prompt")).chain(steps).flat_map(asks) {
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

impl App {
    pub fn ask_autos(&mut self) {
        self.link.cmd("later.plans", json!({}), crate::link::For::Plans);
        self.follow(TOPIC, RECIPES);
        self.follow(TOPIC, TRIGGERS);
        self.read(TRIGGERS, "automations.trigger.ls", json!({}));
        self.read(RECIPES, "automations.tasks", json!({}));
        self.read(FLOWS, "workflows.list", json!({}));
        self.read("starters", "workflows.starters", json!({}));
        self.read(FACTORIES, "factory.names", json!({}));
        self.read("connectors", "connectors.list", json!({}));
        self.read(CALLED, "grid-client.hooks", json!({}));
        self.read("grid", "grid-client.status", json!({}));
        self.link.cmd("crew.list", json!({}), crate::link::For::Crew);
    }

    /// What can be run again by its name, for the search.
    pub fn ask_saved(&mut self) {
        for (key, cmd) in
            [(RECIPES, "automations.tasks"), (TRIGGERS, "automations.trigger.ls"), (FLOWS, "workflows.list"), (FACTORIES, "factory.names")]
        {
            self.read(key, cmd, json!({}));
        }
    }

    /// Your recipes, workflows, factories and triggers by these words.
    pub fn saved_by(&self, words: &[String]) -> Vec<Hit> {
        let mut out = Vec::new();
        let mut each = |key: &str, under: &str, to: &dyn Fn(String) -> To| {
            for x in rows(self, key) {
                let id = x.as_str().unwrap_or_else(|| s(x, "name")).to_owned();
                let title = match key {
                    FACTORIES => factory_name(&id),
                    // as Scheduled calls them
                    RECIPES => title(x).to_owned(),
                    _ => id.clone(),
                };
                if !id.is_empty() && crate::find::has(words, &format!("{title} {id}")) {
                    out.push(Hit { to: to(id), title, under: under.to_owned() });
                }
            }
        };
        each(RECIPES, "Run this recipe", &To::Recipe);
        each(FLOWS, "Run this workflow", &To::Flow);
        each(FACTORIES, "Start this factory", &To::Factory);
        each(TRIGGERS, "Starts by itself", &To::Trigger);
        out
    }

    fn folder_name(&self, path: &str) -> String {
        let hit = self.projects().list.iter().find(|p| p.path == path || p.id == path);
        hit.map_or_else(|| path.rsplit('/').next().unwrap_or_default().to_owned(), |p| p.id.clone())
    }

    pub fn folders(&self, none: &str, now: &str) -> Pairs {
        let mut l = vec![(String::new(), none.to_owned())];
        l.extend(self.projects().list.iter().map(|p| (p.path.clone(), p.id.clone())));
        // one a file names by its name, or that has left the list, stays what it was
        if !l.iter().any(|x| x.0 == now) {
            l.push((now.to_owned(), self.folder_name(now)));
        }
        l
    }

    /// The project the next prompt goes to, as its folder.
    pub fn this_folder(&self) -> String {
        self.projects().list.iter().find(|p| p.id == self.pick.project).map_or_default(|p| p.path.clone())
    }

    /// Which agent, and which of its models.
    fn agent_fields(&self, was: &Value) -> Vec<Field> {
        let mut l = vec![(String::new(), "Same as usual".to_owned())];
        l.extend(self.agents.iter().map(|a| (a.id.clone(), a.name.clone())));
        let mut out = vec![field("agent", "Agent", Kind::Pick(l)).is(s(was, "agent"))];
        for a in self.agents.iter().filter(|a| a.models.len() > 1) {
            let mut m = vec![(String::new(), "Its usual model".to_owned())];
            m.extend(a.models.iter().filter(|x| !x.0.is_empty()).cloned());
            let now = if s(was, "agent") == a.id { s(was, "model") } else { "" };
            out.push(field(&format!("m.{}", a.id), "Model", Kind::Pick(m)).is(now).when("agent", &[&a.id]));
        }
        for a in self.agents.iter().filter(|a| a.efforts.len() > 1) {
            let mut e = vec![(String::new(), "Its usual effort".to_owned())];
            e.extend(a.efforts.iter().filter(|x| !x.is_empty()).map(|x| (x.clone(), super::prompt::effort_name(x))));
            let now = if s(was, "agent") == a.id { s(was, "effort") } else { "" };
            out.push(field(&format!("e.{}", a.id), "Effort", Kind::Pick(e)).is(now).when("agent", &[&a.id]));
        }
        out
    }

    /// The form of one kind of trigger: a new one, or one to change.
    pub fn trigger_form(&mut self, key: &'static str, old: Option<(&str, &Value)>, start: &Value, tx: &mut Tx) {
        let was = old.map_or_else(|| start.clone(), |o| o.1.clone());
        let new = old.is_none();
        let name = old.map(|o| o.0.to_owned());
        let k = kind_of(key);
        let keep = (name.clone(), old.map(|o| o.1.clone()));
        let mut sheet =
            Sheet::new(k.name, if new { if key == "schedule" { "Start" } else { "Start watching" } } else { "Save" }, move |a, v| {
                let name = keep.0.clone().unwrap_or_else(|| slug(s(&v, "name")));
                let bad = if name.is_empty() {
                    Err("Give it a name with letters in it".to_owned())
                } else if keep.0.is_none() && rows(a, TRIGGERS).any(|t| s(t, "name") == name) {
                    Err(format!("There is a {name} already"))
                } else {
                    spec_of(key, &v, keep.1.as_ref())
                };
                match bad {
                    Ok(spec) => a.act(
                        "resources.apply",
                        json!({ "resources": [{ "kind": "trigger", "name": name, "spec": spec }] }),
                        if new { "It's on" } else { "Saved" },
                        &[TRIGGERS],
                    ),
                    Err(e) => a.sheet_says(e),
                }
            });
        if let Some(how) = how(key, &self.here.url, self.on_grid()) {
            sheet = sheet.note(how);
        }
        if new {
            sheet = sheet.with(field("name", "Name", Kind::Line).hint(name_like(key)).must().is(s(&was, "name")));
        }
        for f in self.starts_fields(key, &was, new) {
            sheet = sheet.with(f);
        }
        for f in self.does_fields(key, &was, new) {
            sheet = sheet.with(f);
        }
        if key == "schedule" {
            // said as it's typed: whether it's understood is known before Start
            sheet = sheet.says(|_, v| match (s(v, "when"), wisp_automations_api::words::to_cron(s(v, "when"))) {
                ("", _) => "Say when in your own words: every weekday at 9am, every 2 hours.".to_owned(),
                (_, Some(c)) => format!("{}.", crate::autos::worded(&c)),
                _ => "I don't know that one yet. Try “every Monday at 9am” or “every 2 hours”.".to_owned(),
            });
        }
        self.open_sheet(sheet, tx);
    }

    /// What has to happen for it to start.
    fn starts_fields(&self, key: &str, was: &Value, new: bool) -> Vec<Field> {
        let m = was.get("match").unwrap_or(&Value::Null);
        let mut out = match key {
            "schedule" => {
                vec![field("when", "When", Kind::Line).hint("every Monday at 9am").must().is(&crate::autos::worded(s(was, "cron")))]
            }
            "ci" => vec![field("branch", "On the branch", Kind::Line).hint("Any branch").is(s(was, "branch"))],
            "issues" => vec![field("label", "The label", Kind::Line).hint("bug").must().is(s(was, "label"))],
            "linear" => vec![field("label", "Only with the label", Kind::Line).hint("Any issue").is(s(m, "data.labels.name"))],
            "slack" => {
                let who: Vec<&str> = was.get("users").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
                vec![
                    field("users", "Who may start it", Kind::Line).hint("Slack member ids: U01ABC, U02DEF").must().is(&who.join(", ")),
                    field("keyword", "Only with the word", Kind::Line).hint("Any mention").is(s(m, "keyword")),
                ]
            }
            "mcp" => self.event_fields(m),
            _ => Vec::new(),
        };
        if kind_of(key).on_the_web() {
            let hint = if new { secret_hint(key) } else { "The one it has. Type to replace it" };
            let f = field("secret", "Secret", Kind::Secret).hint(hint);
            out.push(if new { f.must() } else { f });
            if key == "webhook" {
                out.push(
                    field("header", "Signed in the header", Kind::Line).hint("Only if the caller signs its calls").is(s(was, "header")),
                );
            }
        }
        if matches!(key, "issues" | "review") {
            out.extend(filter_fields(key, m));
        }
        if kind_of(key).polled {
            let every = was.get("every").and_then(Value::as_i64).unwrap_or(5).to_string();
            let mut l = pairs(&[("2", "2 minutes"), ("5", "5 minutes"), ("15", "15 minutes"), ("60", "Hour")]);
            if !l.iter().any(|x| x.0 == every) {
                l.push((every.clone(), format!("{every} minutes")));
            }
            out.push(field("every", "Looks every", Kind::Pick(l)).is(&every));
        }
        out
    }

    fn event_fields(&self, m: &Value) -> Vec<Field> {
        let mut out = vec![
            field("connector", "Connector", Kind::Pick(vec![(s(m, "connector").to_owned(), s(m, "connector").to_owned())]))
                .is(s(m, "connector")),
        ];
        let events: Vec<&Value> = self.got("events").get("events").and_then(Value::as_array).into_iter().flatten().collect();
        let mut names: Pairs = events.iter().map(|e| (s(e, "name").to_owned(), s(e, "name").to_owned())).collect();
        let now = if s(m, "event").is_empty() { names.first().map_or_default(|x| x.0.clone()) } else { s(m, "event").to_owned() };
        if !names.iter().any(|x| x.0 == now) {
            names.push((now.clone(), now.clone()));
        }
        out.push(field("event", "When it sends", Kind::Pick(names)).is(&now));
        for e in events {
            let props = e.pointer("/inputSchema/properties").and_then(Value::as_object);
            for (k, p) in props.into_iter().flatten() {
                let old = m.get("arguments").and_then(|a| a.get(k)).filter(|_| s(e, "name") == now);
                let old = old.map_or_default(|x| x.as_str().map_or_else(|| x.to_string(), str::to_owned));
                let id = format!("args.{}.{k}", flat(s(e, "name")));
                let mut l = vec![(String::new(), "Any".to_owned())];
                if let Some(e) = p.get("enum").and_then(Value::as_array) {
                    l.extend(e.iter().filter_map(Value::as_str).map(|x| (x.to_owned(), x.to_owned())));
                } else if s(p, "type") == "boolean" {
                    l.extend(pairs(&[("true", "Yes"), ("false", "No")]));
                }
                let f = if l.len() > 1 { field(&id, k, Kind::Pick(l)) } else { field(&id, k, Kind::Line).hint(s(p, "description")) };
                out.push(f.is(&old).when("event", &[s(e, "name")]));
            }
        }
        let how = pairs(&[("", "However it can"), ("webhook", "It calls"), ("push", "Kept open"), ("poll", "Asked now and then")]);
        out.push(field("delivery", "How it arrives", Kind::Pick(how)).is(s(m, "delivery")));
        out
    }

    /// What it does then: a prompt or a saved one, who takes it, where and how freely.
    fn does_fields(&self, key: &str, was: &Value, new: bool) -> Vec<Field> {
        let mut out = Vec::new();
        let mut saved = vec![(String::new(), "A prompt".to_owned())];
        // one that asks for blanks has nobody there to fill them in
        saved.extend(rows(self, RECIPES).filter(|r| blanks(r).is_empty()).map(|r| (s(r, "name").to_owned(), title(r).to_owned())));
        if !saved.iter().any(|x| x.0 == s(was, "task")) {
            saved.push((s(was, "task").to_owned(), s(was, "task").to_owned()));
        }
        if saved.len() > 1 {
            out.push(field("does", "What it does", Kind::Pick(saved)).is(s(was, "task")));
        }
        let words = if new && s(was, "prompt").is_empty() { prompt_of(key) } else { s(was, "prompt") };
        let f = field("prompt", "Prompt", Kind::Area).hint("What should it do?").is(words);
        let f = if words.contains('{') { f.under("What's in braces is filled in with what happened.") } else { f };
        out.push(if out.is_empty() { f } else { f.when("does", &[""]) });
        let mut who = vec![(String::new(), "A new task".to_owned())];
        who.extend(self.crew.iter().map(|m| (s(m, "id").to_owned(), s(m, "name").to_owned())));
        if who.len() > 1 {
            out.push(field("crew", "Who takes it", Kind::Pick(who)).is(s(was, "crew")));
        }
        let place = if new && s(was, "project").is_empty() { self.this_folder() } else { s(was, "project").to_owned() };
        let none = if matches!(key, "finished" | "done") { "Any project" } else { "No project" };
        out.push(field("project", "Project", Kind::Pick(self.folders(none, &place))).is(&place));
        let outside = kind_of(key).outside;
        let mode = if s(was, "mode").is_empty() { if outside { "plan" } else { "auto" } } else { s(was, "mode") };
        let mut m =
            field("mode", "How freely", Kind::Pick(super::prompt::MODES.iter().map(|x| (x.0.to_owned(), x.1.to_owned())).collect()))
                .is(mode);
        if outside {
            m = m.hint("Others write what comes in, so it can steer the agent. Plan only reads; Full auto runs commands without asking.");
        }
        let mut rest = vec![m];
        rest.extend(self.agent_fields(was));
        let one = self.crew.is_empty();
        out.extend(rest.into_iter().map(|f| if one || f.when.is_some() { f } else { f.when("crew", &[""]) }));
        out
    }

    /// An event from a connector: its kinds are asked for first.
    fn connector_event(&mut self, id: &str, old: Option<(String, Value)>) {
        let from = id.to_owned();
        self.reads.remove("events");
        self.then("", "connectors.events", json!({ "id": id }), move |a, r| match r {
            Ok(v) if v.get("events").and_then(Value::as_array).is_some_and(|l| !l.is_empty()) => {
                a.reads.entry("events".to_owned()).or_default().v = Some(v);
                a.next_form = Some((from, old));
            }
            Ok(_) => a.say(format!("{from} doesn't send events")),
            Err(e) => a.say(e),
        });
    }

    /// What this task was asked and ran on, as a prompt to use again: the form opens filled.
    pub fn keep_prompt(&mut self, id: &str) {
        let title = self.task(id).map_or("", |t| s(t, "title")).to_owned();
        self.then(id, "runtime.spec", json!({ "id": id }), move |a, r| match r {
            Ok(mut v) => {
                (v["title"], v["project"]) = (json!(title), v["cwd"].clone());
                a.next_recipe = Some(v);
            }
            Err(e) => a.say(e),
        });
    }

    /// Opens the form that waited for a connector's answer.
    pub fn form_came(&mut self, tx: &mut Tx) {
        if std::mem::take(&mut self.to_prompt) {
            tx.focus("prompt", false);
        }
        if let Some(start) = self.next_recipe.take() {
            self.recipe_form(None, &start, tx);
        }
        let Some((from, old)) = self.next_form.take() else { return };
        let start = json!({ "match": { "connector": from } });
        self.trigger_form("mcp", old.as_ref().map(|o| (o.0.as_str(), &o.1)), &start, tx);
    }

    pub fn change_trigger(&mut self, name: &str, tx: &mut Tx) {
        let Some(spec) = rows(self, TRIGGERS).find(|t| s(t, "name") == name).map(|t| t["spec"].clone()) else { return };
        match key_of(&spec) {
            Some("mcp") => {
                let from = s(&spec["match"], "connector").to_owned();
                self.connector_event(&from, Some((name.to_owned(), spec)));
            }
            Some(k) => self.trigger_form(k, Some((name, &spec)), &Value::Null, tx),
            None => self.say("Only its file can change this one".to_owned()),
        }
    }

    fn new_menu(&mut self, at: &'static str, tx: &mut Tx) {
        let mut m = PopupMenu::new().item(PopupItem::new("k-schedule", TIME));
        for g in [GITHUB, WISP] {
            m = m.submenu(
                g,
                KINDS.iter().filter(|k| k.group == g).fold(PopupMenu::new(), |m, k| m.item(PopupItem::new(format!("k-{}", k.key), k.name))),
            );
        }
        let mut from = PopupMenu::new();
        for k in KINDS.iter().filter(|k| k.group == APP) {
            if k.key != "mcp" {
                from = from.item(PopupItem::new(format!("k-{}", k.key), k.name));
                continue;
            }
            let on: Vec<&Value> = self.got("connectors").get("connectors").and_then(Value::as_array).into_iter().flatten().collect();
            for c in on.iter().filter(|c| s(c, "transport") == "remote" && c["enabled"] == json!(true)) {
                from = from.item(PopupItem::new(format!("c-{}", s(c, "id")), format!("An event from {}", s(c, "name"))));
            }
        }
        m = m
            .submenu(APP, from)
            .separator()
            .item(PopupItem::new("recipe", "A recipe: a prompt to run again"))
            .item(PopupItem::new("flow", "A workflow"));
        tx.popup_menu(m, at, |s: &mut Self, picked, tx| match picked {
            Some("recipe") => s.recipe_form(None, &Value::Null, tx),
            Some("flow") => s.describe_flow(None),
            Some(k) => {
                if let Some(c) = k.strip_prefix("c-") {
                    s.connector_event(c, None);
                } else if let Some(k) = KINDS.iter().find(|x| k.strip_prefix("k-") == Some(x.key)) {
                    s.trigger_form(k.key, None, &Value::Null, tx);
                }
            }
            None => {}
        });
    }

    fn trigger_menu(&self, name: &str, tx: &mut Tx, at: impl Into<rune::PopupAnchor>) {
        let Some(t) = rows(self, TRIGGERS).find(|t| s(t, "name") == name) else { return };
        let mut m = PopupMenu::new();
        if let Some(f) = fires(&t["spec"]) {
            m = m.item(PopupItem::new("fire", f));
        }
        m = m.item(PopupItem::new("test", "Would it have started?")).item(PopupItem::new("log", "What it did")).separator();
        if s(&t["spec"], "on") == "webhook" {
            m = m
                .item(PopupItem::new("grid", "Make an address anything can reach").enabled(self.on_grid()))
                .item(PopupItem::new("address", "Copy its address on this network"));
            let mut stop = PopupMenu::new();
            let made: Vec<&Value> = rows(self, CALLED).filter(|h| s(h, "trigger") == name).collect();
            for h in &made {
                let when = crate::clock::said(h.get("createdAt").and_then(Value::as_i64).unwrap_or(0), now_ms());
                stop = stop.item(PopupItem::new(format!("h-{}", s(h, "id")), format!("The one ending in {}, made {when}", s(h, "hint"))));
            }
            if !made.is_empty() {
                m = m.submenu("Stop an address", stop);
            }
            m = m.separator();
        }
        m = m
            .item(PopupItem::new("edit", "Edit").enabled(key_of(&t["spec"]).is_some()))
            .item(PopupItem::new("delete", "Delete…").destructive(true));
        let name = name.to_owned();
        tx.popup_menu(m, at, move |a: &mut Self, picked, tx| match picked {
            Some("fire") => a.fire(&name),
            Some("edit") => a.change_trigger(&name, tx),
            Some("address") => a.copied(format!("{}/api/triggers/{name}", a.here.url), "its web address", tx),
            Some("grid") => a.act("grid-client.hooksCreate", json!({ "trigger": name }), "", &[CALLED]),
            Some("log") => a.look("What it did", "automations.trigger.log", json!({ "name": name }), log_says),
            Some("test") => a.look("Would it have started?", "automations.trigger.test", json!({ "name": name, "last": 5 }), test_says),
            Some("delete") => {
                let gone = name.clone();
                a.sure(&format!("Delete {name}?"), "It won't start anything any more. The tasks it started stay.", "Delete", move |a| {
                    a.act("resources.apply", json!({ "resources": [], "destroy": [format!("trigger.{gone}")] }), "Deleted", &[TRIGGERS]);
                });
            }
            Some(k) => {
                let Some(id) = k.strip_prefix("h-").map(str::to_owned) else { return };
                a.sure("Stop this address?", "What still calls it gets nothing. Others go on.", "Stop it", move |a| {
                    a.act("grid-client.hooksRevoke", json!({ "id": id }), "Nothing answers there now", &[CALLED]);
                });
            }
            None => {}
        });
    }

    /// This computer is on a grid, which can pass calls on to it.
    fn on_grid(&self) -> bool {
        self.got("grid").pointer("/computer/on") == Some(&json!(true))
    }

    fn fire(&mut self, name: &str) {
        let n = name.to_owned();
        self.then("", "automations.trigger.fire", json!({ "name": name }), move |a, r| {
            match r {
                Ok(v) if !s(&v, "session").is_empty() => a.say(format!("{n} started a task")),
                Ok(v) if !s(&v, "why").is_empty() => a.say(s(&v, "why").to_owned()),
                Ok(_) => a.say("Nothing new to start on".to_owned()),
                Err(e) => a.say(e),
            }
            a.reread(&[TRIGGERS.to_owned()]);
        });
    }

    /// Asks, then shows the answer in a box to read.
    fn look(&mut self, title: &'static str, cmd: &str, args: Value, says: fn(&Value) -> String) {
        self.then("", cmd, args, move |a, r| match r {
            Ok(v) => a.sheet = Some(Sheet::new(title, "", |_, _| {}).note(says(&v))),
            Err(e) => a.say(e),
        });
    }

    fn flip(&mut self, name: &str, on: bool) {
        // it moves at once; the next read says what became of it
        if let Some(t) = self
            .reads
            .get_mut(TRIGGERS)
            .and_then(|r| r.v.as_mut())
            .and_then(Value::as_array_mut)
            .and_then(|l| l.iter_mut().find(|t| s(t, "name") == name))
        {
            t["state"] = json!(if on { "on" } else { "off" });
        }
        self.act("automations.trigger.switch", json!({ "name": name, "on": on }), "", &[TRIGGERS]);
    }

    pub fn recipe_form(&mut self, old: Option<&str>, start: &Value, tx: &mut Tx) {
        let was = old.and_then(|n| rows(self, RECIPES).find(|r| s(r, "name") == n)).cloned().unwrap_or_else(|| start.clone());
        let before = old.map(str::to_owned);
        let base = if old.is_some() { was.clone() } else { json!({}) };
        let mut sheet = Sheet::new(if old.is_some() { "Change it" } else { "New recipe" }, "Save", move |a, v| {
            let (title, mut key) = (s(&v, "name").to_owned(), recipe_key(s(&v, "name")));
            if let Some(b) = before.as_ref().filter(|b| recipe_key(title_of(&base)) == key || **b == key) {
                key.clone_from(b);
            }
            if key.is_empty() {
                return a.sheet_says("Give it a name with letters in it".to_owned());
            }
            let mut out = base.clone();
            for k in ["title", "project", "mode", "agent", "model", "effort"] {
                if let Some(o) = out.as_object_mut() {
                    o.remove(k);
                }
            }
            (out["name"], out["prompt"]) = (json!(key), v["prompt"].clone());
            if title != key {
                out["title"] = json!(title);
            }
            for k in ["project", "mode", "agent"] {
                if !s(&v, k).is_empty() {
                    out[k] = v[k].clone();
                }
            }
            if let Some(m) = v.pointer(&format!("/m/{}", s(&v, "agent"))) {
                out["model"] = m.clone();
            }
            let effort = crate::autos::effort_of(&v, s(&base, "effort"));
            if !effort.is_empty() {
                out["effort"] = json!(effort);
            }
            // a new name is a new prompt: the old one goes once this one is in
            if let Some(b) = before.as_ref().filter(|b| **b != key) {
                a.link.cmd("automations.task.remove", json!({ "name": b }), crate::link::For::Other);
            }
            a.act("automations.task.set", out, "Saved", &[RECIPES]);
        })
        .note("Run it from here, from a trigger, or with / in the box. {version} in it is asked for each time.")
        .with(field("name", "Name", Kind::Line).hint("Release notes").must().is(title_of(&was)))
        .with(field("prompt", "Prompt", Kind::Area).hint("Write the release notes for {version}").must().is(s(&was, "prompt")))
        .with(field("project", "Project", Kind::Pick(self.folders("Any project", s(&was, "project")))).is(s(&was, "project")));
        let mut m = pairs(&[("", "As usual")]);
        m.extend(super::prompt::MODES.iter().map(|x| (x.0.to_owned(), x.1.to_owned())));
        sheet = sheet.with(field("mode", "How freely", Kind::Pick(m)).is(s(&was, "mode")));
        for f in self.agent_fields(&was) {
            sheet = sheet.with(f);
        }
        self.open_sheet(sheet, tx);
    }

    /// Runs a recipe: its blanks are asked for, and where, when it doesn't say.
    pub fn run_recipe(&mut self, name: &str, tx: &mut Tx) {
        let Some(r) = rows(self, RECIPES).find(|r| s(r, "name") == name).cloned() else { return };
        let key = name.to_owned();
        let mut sheet = Sheet::new(title(&r), "Run it", move |a, v| {
            let mut args = json!({ "name": key });
            if let Some(p) = v.get("p") {
                args["params"] = p.clone();
            }
            if !s(&v, "project").is_empty() {
                args["over"] = json!({ "project": s(&v, "project") });
            }
            a.act("automations.task.run", args, "", &[]);
        })
        .note(s(&r, "prompt"));
        for p in blanks(&r) {
            sheet = sheet.with(field(&format!("p.{p}"), &p, Kind::Line).must());
        }
        if s(&r, "project").is_empty() {
            let now = self.this_folder();
            sheet = sheet.with(field("project", "Project", Kind::Pick(self.folders("No project", &now))).is(&now));
        }
        self.open_sheet(sheet, tx);
    }

    pub fn read_recipes(&mut self) {
        self.read(RECIPES, "automations.tasks", json!({}));
    }

    fn recipe_menu(&self, name: &str, tx: &mut Tx, at: impl Into<rune::PopupAnchor>) {
        let blanks = rows(self, RECIPES).find(|r| s(r, "name") == name).is_some_and(|r| !blanks(r).is_empty());
        let m = PopupMenu::new()
            .item(PopupItem::new("run", "Run"))
            .item(PopupItem::new("when", "Run it on a schedule").enabled(!blanks))
            .separator()
            .item(PopupItem::new("edit", "Edit"))
            .item(PopupItem::new("delete", "Delete…").destructive(true));
        let name = name.to_owned();
        tx.popup_menu(m, at, move |a: &mut Self, picked, tx| match picked {
            Some("run") => a.run_recipe(&name, tx),
            Some("when") => a.trigger_form("schedule", None, &json!({ "name": slug(&name), "task": name }), tx),
            Some("edit") => a.recipe_form(Some(&name), &Value::Null, tx),
            Some("delete") => {
                let gone = name.clone();
                a.sure(&format!("Delete {name}?"), "A trigger that runs it will have nothing to run.", "Delete", move |a| {
                    a.act("automations.task.remove", json!({ "name": gone }), "Deleted", &[RECIPES]);
                });
            }
            _ => {}
        });
    }

    fn flow(&self, name: &str) -> Option<&Value> {
        rows(self, FLOWS).chain(rows(self, "starters")).find(|w| s(w, "name") == name)
    }

    pub fn run_flow(&mut self, name: &str, tx: &mut Tx) {
        let Some(w) = self.flow(name).cloned() else { return };
        let own = rows(self, FLOWS).any(|x| s(x, "name") == name);
        let (key, inputs) = (name.to_owned(), w.get("inputs").cloned().unwrap_or_default());
        let spec = (!own).then(|| spec_only(&w));
        let kinds = inputs.clone();
        let mut sheet = Sheet::new(&capital(name), "Run it", move |a, v| {
            let mut given = v.get("in").cloned().unwrap_or_else(|| json!({}));
            for (k, was) in kinds.as_object().into_iter().flatten() {
                // a number stays one, a list stays a list: only words are sent as words
                if let (false, Some(x)) = (was.is_string(), given.get(k).and_then(Value::as_str)) {
                    let x = serde_json::from_str(x).unwrap_or_else(|_| json!(x));
                    given[k] = x;
                }
            }
            let mut args = json!({ "name": key, "inputs": given });
            if let Some(s) = &spec {
                args["spec"] = s.clone();
            }
            if !s(&v, "project").is_empty() {
                args["project"] = v["project"].clone();
            }
            a.act("workflows.run", args, "", &[]);
        })
        .note(flow_says(&w));
        for (k, was) in inputs.as_object().into_iter().flatten() {
            let now = was.as_str().map_or_else(|| if was.is_null() { String::new() } else { was.to_string() }, str::to_owned);
            sheet = sheet.with(field(&format!("in.{k}"), &capital(k), Kind::Line).is(&now));
        }
        if s(&w, "project").is_empty() {
            let now = self.this_folder();
            sheet = sheet.with(field("project", "Project", Kind::Pick(self.folders("No project", &now))).is(&now));
        }
        self.open_sheet(sheet, tx);
    }

    /// A workflow is a file an agent writes well: you say what it's for.
    fn describe_flow(&mut self, name: Option<&str>) {
        self.go(Page::New);
        self.write(&name.map_or_else(
            || "Make a wisp workflow and save it under a short name. What it should do: ".to_owned(),
            |n| format!("Change the wisp workflow “{n}”: "),
        ));
        self.to_prompt = true;
    }

    fn flow_menu(&self, name: &str, tx: &mut Tx, at: impl Into<rune::PopupAnchor>) {
        let own = rows(self, FLOWS).any(|x| s(x, "name") == name);
        let mut m = PopupMenu::new().item(PopupItem::new("run", "Run")).separator();
        m = if own {
            m.item(PopupItem::new("edit", "Change it with an agent")).item(PopupItem::new("delete", "Delete…").destructive(true))
        } else {
            m.item(PopupItem::new("keep", "Keep a copy to change"))
        };
        let name = name.to_owned();
        tx.popup_menu(m, at, move |a: &mut Self, picked, tx| match picked {
            Some("run") => a.run_flow(&name, tx),
            Some("edit") => a.describe_flow(Some(&name)),
            Some("keep") => {
                if let Some(w) = a.flow(&name).cloned() {
                    a.act("workflows.set", w, "It's yours to change", &[FLOWS]);
                }
            }
            Some("delete") => {
                let gone = name.clone();
                a.sure(&format!("Delete {name}?"), "Its runs stay on their tasks.", "Delete", move |a| {
                    a.act("workflows.remove", json!({ "name": gone }), "Deleted", &[FLOWS]);
                });
            }
            _ => {}
        });
    }

    pub fn run_factory(&mut self, name: &str, tx: &mut Tx) {
        let key = name.to_owned();
        let now = self.this_folder();
        let folders = self.folders("No project", &now);
        let sheet = Sheet::new(&factory_name(name), "Start", move |a, v| {
            a.act("runtime.create", json!({ "prompt": v["prompt"], "cwd": s(&v, "project"), "factory": key }), "", &[]);
        })
        .with(field("prompt", "What should it make?", Kind::Area).must())
        .with(field("project", "Project", Kind::Pick(folders)).is(&now).must());
        self.open_sheet(sheet, tx);
    }

    /// The form stays, with why it can't be sent.
    pub fn sheet_says(&mut self, why: String) {
        if let Some(s) = &mut self.sheet {
            s.bad = why;
            s.busy = false;
        }
    }
}

/// How to set up the other side.
fn how(key: &str, url: &str, grid: bool) -> Option<String> {
    let at = "its web address";
    let where_ = if grid {
        "Its menu makes that address once it's saved.".to_owned()
    } else {
        format!(
            "That's {url}/api/triggers/ and its name, for what's on this network. With wisp Grid on, its menu makes one anything can reach."
        )
    };
    Some(match key {
        "webhook" => format!("Send JSON to {at}. {{{{body.ref}}}} in the prompt is that field of it, {{{{text}}}} is all of it. {where_}"),
        "slack" => "Mention your Slack app from one of these people. Slack is set up under Settings, Messages.".to_owned(),
        "linear" => format!("In Linear, under Settings, API, Webhooks, add {at}, for Issues. {where_}"),
        "sentry" => format!("In Sentry, add an internal integration that sends issues to {at}. {where_}"),
        "pagerduty" => format!("In PagerDuty, add a webhook (v3) for incidents that sends to {at}. {where_}"),
        "ci" | "issues" | "review" => "It asks GitHub as you, with the gh command on this computer.".to_owned(),
        _ => return None,
    })
}

/// A name such a one could have.
fn name_like(key: &str) -> &'static str {
    match key {
        "schedule" => "weekly-tidy",
        "ci" => "red-main",
        "issues" | "linear" => "new-bugs",
        "review" => "first-look",
        "finished" | "done" => "after-each-task",
        "slack" => "from-slack",
        "sentry" => "errors",
        "pagerduty" => "on-call",
        _ => "deploys",
    }
}

fn secret_hint(key: &str) -> &'static str {
    if key == "webhook" { "Sent as x-wisp-secret, or used to sign each call" } else { "It shows this when you make the webhook" }
}

fn filter_fields(key: &str, m: &Value) -> Vec<Field> {
    let f = filters_of(key, m).0;
    let whose: &[(&str, &str)] = if key == "issues" {
        &[("", "Anyone's"), ("assigned", "Assigned to me"), ("opened", "Mine")]
    } else {
        &[("", "Anyone's"), ("asked", "Asked of me")]
    };
    let mut out = vec![
        field("whose", "Whose", Kind::Pick(pairs(whose))).is(s(&f, "whose")),
        field("from", "Written by", Kind::Pick(pairs(&[("", "Anyone"), ("people", "People, not bots"), ("trusted", "Who may push")])))
            .is(s(&f, "from")),
        field("milestone", "Only in the milestone", Kind::Line).hint("Any").is(s(&f, "milestone")),
    ];
    if key == "review" {
        out.push(
            field("size", "At most", Kind::Pick(pairs(&[("", "Any size"), ("100", "100 lines"), ("400", "400"), ("1000", "1,000")])))
                .is(s(&f, "size")),
        );
        out.push(field("paths", "Only touching", Kind::Line).hint("src/**, !**/*.md").is(s(&f, "paths")));
        out.push(field("drafts", "Leave drafts alone", Kind::Switch).on(f["drafts"] == json!(true)));
    }
    out
}

fn fires(spec: &Value) -> Option<&'static str> {
    match key_of(spec) {
        Some("schedule") => Some("Run now"),
        Some("ci" | "issues" | "review") => Some("Look now"),
        _ => (s(spec, "on") == "manual").then_some("Run now"),
    }
}

fn title(r: &Value) -> &str {
    title_of(r)
}

fn title_of(r: &Value) -> &str {
    if s(r, "title").is_empty() { s(r, "name") } else { s(r, "title") }
}

/// A workflow without its name, as a run takes it.
fn spec_only(w: &Value) -> Value {
    let mut w = w.clone();
    if let Some(o) = w.as_object_mut() {
        o.remove("name");
    }
    w
}

fn flow_says(w: &Value) -> String {
    let n = w.get("tasks").and_then(Value::as_object).map_or(0, serde_json::Map::len);
    match (s(w, "description"), n) {
        ("", 1) => "One step".to_owned(),
        ("", n) => format!("{} steps", super::home::number(n)),
        (d, _) => d.to_owned(),
    }
}

fn factory_name(n: &str) -> String {
    if n == "default" { "Factory".to_owned() } else { n.to_owned() }
}

fn log_says(v: &Value) -> String {
    let l: Vec<String> = v
        .as_array()
        .into_iter()
        .flatten()
        .take(20)
        .map(|x| {
            let what = match s(x, "result") {
                "started" => "Started a task",
                "done" => "Its task finished",
                "failed" => "Its task failed",
                "queued" => "Waited its turn",
                "skipped" => "Left it",
                "held" => "Held for your yes",
                r => r,
            };
            let why = if s(x, "why").is_empty() { String::new() } else { format!(": {}", s(x, "why")) };
            format!("{}  {what}{why}", crate::clock::said(x.get("at").and_then(Value::as_i64).unwrap_or(0), now_ms()))
        })
        .collect();
    if l.is_empty() { "Nothing yet.".to_owned() } else { l.join("\n") }
}

fn test_says(v: &Value) -> String {
    let l: Vec<String> = v
        .as_array()
        .into_iter()
        .flatten()
        .map(|x| {
            let went = if s(x, "result") == "started" || s(x, "result") == "would" { "Yes" } else { "No" };
            let why = if s(x, "why").is_empty() { String::new() } else { format!(" ({})", s(x, "why")) };
            format!("{went}: {}{why}", s(x, "summary"))
        })
        .collect();
    if l.is_empty() { "Nothing like it has happened since wisp started keeping track.".to_owned() } else { l.join("\n") }
}

/// The page.
pub fn view(app: &App, l: &Look) -> El {
    let soon = super::lists::soon(app);
    let on = rows(app, TRIGGERS).filter(|t| s(t, "from") == "trigger" && s(t, "state") != "off").count();
    // what couldn't be read isn't nothing
    let unsure = app.unread(TRIGGERS).is_some();
    let title = match soon.iter().filter(|x| x.at.is_some()).count() + on {
        0 => "Nothing starts by itself".to_owned(),
        1 => "One thing starts by itself".to_owned(),
        n => format!("{} things start by themselves", super::home::number(n)),
    };
    let add = button("new-auto", "New", true, l).on_press(|s: &mut App, tx: &mut Tx| s.new_menu("new-auto", tx));
    let sub = if unsure {
        "What starts by itself, and what waits for you to press Run.".to_owned()
    } else {
        format!("{title}, on a schedule or when something happens. The rest waits for you to press Run.")
    };
    let mut c = col().w_full().child(super::titled("Automations".to_owned(), sub, add, l));
    if !soon.is_empty() {
        c = c.child(part("Coming up", Vec::new(), soon.into_iter().map(|x| super::lists::soon_line(x, l)).collect(), l));
    }
    let shown = |c: El| col().w_full().h_full().child(header(None, None, Vec::new(), l)).child(column("scheduled", c, l));
    // all three at once: one that came in over another would move what you're about to press
    let three = [TRIGGERS, RECIPES, FLOWS].map(|k| (k, app.unread(k).is_some(), app.reads.get(k).is_some_and(|r| !r.bad.is_empty())));
    if three.iter().any(|x| x.1 && !x.2) {
        return shown(c.child(super::desk::quiet("One moment", l)));
    }
    if three.iter().all(|x| x.1) {
        return shown(c.child(super::desk::unread_all(app, &three.map(|x| x.0), l)));
    }
    // each is made where it's listed
    let new = |key: &str, what: &str| act(key, "New", l).label(what.to_owned()).mr(-8.0);
    let when = new("new-when", "New automation").on_press(|s: &mut App, tx: &mut Tx| s.new_menu("new-when", tx));
    c = c.child(part("On its own", vec![when], triggers(app, l), l));
    let recipe = new("new-recipe", "New recipe").on_press(|s: &mut App, tx: &mut Tx| s.recipe_form(None, &Value::Null, tx));
    c = c.child(part("Recipes", vec![recipe], recipes(app, l), l));
    let flow = new("new-flow", "New workflow").on_press(|s: &mut App| s.describe_flow(None));
    c = c.child(part("Workflows", vec![flow], flows(app, l), l));
    let f: Vec<El> = rows(app, FACTORIES).map(|x| factory(x, l)).collect();
    if !f.is_empty() {
        c = c.child(part("Factories", Vec::new(), f, l));
    }
    shown(c)
}

fn none(app: &App, key: &str, say: &str, l: &Look) -> Vec<El> {
    super::desk::instead(app, key, say, l)
}

fn triggers(app: &App, l: &Look) -> Vec<El> {
    let out: Vec<El> = rows(app, TRIGGERS).filter(|t| s(t, "from") == "trigger").map(|t| trigger(app, t, l)).collect();
    if out.is_empty() { none(app, TRIGGERS, "Nothing yet. New has a schedule, GitHub, Slack and more.", l) } else { out }
}

fn trigger(app: &App, t: &Value, l: &Look) -> El {
    let (name, spec, on) = (s(t, "name").to_owned(), &t["spec"], s(t, "state") != "off");
    let who = app.member(s(spec, "crew")).map_or_default(|m| s(m, "name"));
    let mut under = said(spec, &app.folder_name(s(spec, "project")), who);
    if !s(t, "why").is_empty() {
        s(t, "why").clone_into(&mut under);
    } else if let Some(at) = t.get("lastRunAt").and_then(Value::as_i64) {
        under = format!("{under}. Last {}", lower(&crate::clock::said(at, now_ms())));
    }
    let bad = matches!(s(t, "state"), "failing" | "held");
    // calls from outside are refused until you say they may come in
    let shut = on && s(spec, "on") == "webhook" && app.conf(HOOKS) != &json!(true);
    if shut {
        "Calls from other services are refused for now".clone_into(&mut under);
    }
    let (a, b, c) = (name.clone(), name.clone(), name.clone());
    let key = format!("tm-{name}");
    let anchor = key.clone();
    let mut end = Vec::new();
    if shut {
        end.push(act(&format!("let-{name}"), "Let them in", l).on_press(|s: &mut App| s.set(HOOKS, &json!(true))));
    } else if s(t, "state") == "held" {
        let n = name.clone();
        end.push(
            act(&format!("resume-{name}"), "Carry on", l)
                .on_press(move |s: &mut App| s.act("automations.trigger.resume", json!({ "name": n }), "", &[TRIGGERS])),
        );
    } else if t.get("awaiting").and_then(Value::as_i64).unwrap_or(0) > 0 {
        let n = name.clone();
        end.push(
            act(&format!("yes-{name}"), "Let it start", l)
                .on_press(move |s: &mut App| s.act("automations.trigger.approve", json!({ "name": n }), "", &[TRIGGERS])),
        );
    } else if let Some(f) = fires(spec).filter(|_| on) {
        end.push(act(&format!("fire-{name}"), f, l).on_press(move |s: &mut App| s.fire(&a)));
    }
    end.push(icon_button(&key, &icons::MORE, "More", l).on_press(move |s: &mut App, tx: &mut Tx| s.trigger_menu(&b, tx, anchor.as_str())));
    end.push(super::settings::switch(&format!("on-{name}"), &name, on, l).on_press(move |s: &mut App| s.flip(&c, !on)));
    let mark = bad.then(|| el().w(12.0).child(super::mark(l.t.ask)));
    line(&format!("t-{name}"), mark, &name, &under, end, l)
}

/// The recipes, to pick one where you write.
pub fn kept(app: &App, l: &Look) -> El {
    let out: Vec<El> = rows(app, RECIPES)
        .map(|r| {
            let name = s(r, "name").to_owned();
            let says = super::home::first_line(s(r, "prompt"));
            super::prompt::option(&format!("kept-{name}"), title(r), Some(says.as_str()), false, l).on_press(
                move |s: &mut App, tx: &mut Tx| {
                    s.pop = None;
                    s.run_recipe(&name, tx);
                },
            )
        })
        .collect();
    let out = if out.is_empty() {
        // as far in as a row's own words
        vec![col().w_full().px(12.0).children(none(app, RECIPES, "None yet. Save a task's prompt, or make one in Automations.", l))]
    } else {
        out
    };
    super::picker::lines(out)
}

fn recipes(app: &App, l: &Look) -> Vec<El> {
    let out: Vec<El> = rows(app, RECIPES)
        .map(|r| {
            let name = s(r, "name").to_owned();
            let (a, b, key) = (name.clone(), name.clone(), format!("rm-{name}"));
            let anchor = key.clone();
            let end = vec![
                act(&format!("run-{name}"), "Run", l).on_press(move |s: &mut App, tx: &mut Tx| s.run_recipe(&a, tx)),
                icon_button(&key, &icons::MORE, "More", l).on_press(move |s: &mut App, tx: &mut Tx| s.recipe_menu(&b, tx, anchor.as_str())),
            ];
            line(&format!("r-{name}"), None, title(r), &super::home::first_line(s(r, "prompt")), end, l)
        })
        .collect();
    if out.is_empty() { none(app, RECIPES, "Keep a prompt you use often, with blanks for what changes.", l) } else { out }
}

fn flows(app: &App, l: &Look) -> Vec<El> {
    let own: Vec<&Value> = rows(app, FLOWS).collect();
    let others = rows(app, "starters").filter(|x| !own.iter().any(|o| s(o, "name") == s(x, "name")));
    let out: Vec<El> = own
        .iter()
        .copied()
        .chain(others)
        .map(|w| {
            let name = s(w, "name").to_owned();
            let (a, b, key) = (name.clone(), name.clone(), format!("wm-{name}"));
            let anchor = key.clone();
            let end = vec![
                act(&format!("flow-{name}"), "Run", l).on_press(move |s: &mut App, tx: &mut Tx| s.run_flow(&a, tx)),
                icon_button(&key, &icons::MORE, "More", l).on_press(move |s: &mut App, tx: &mut Tx| s.flow_menu(&b, tx, anchor.as_str())),
            ];
            line(&format!("w-{name}"), None, &name, &flow_says(w), end, l)
        })
        .collect();
    if out.is_empty() { none(app, FLOWS, "Steps several agents take together.", l) } else { out }
}

fn factory(f: &Value, l: &Look) -> El {
    let name = s(f, "name").to_owned();
    let run = name.clone();
    let under = if s(f, "description").is_empty() {
        let st: Vec<&str> = f.get("stations").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
        st.join(", then ")
    } else {
        s(f, "description").to_owned()
    };
    let end = vec![act(&format!("make-{name}"), "Start a task", l).on_press(move |s: &mut App, tx: &mut Tx| s.run_factory(&run, tx))];
    line(&format!("f-{name}"), None, &factory_name(&name), &under, end, l)
}

fn lower(x: &str) -> String {
    let mut c = x.chars();
    c.next().map_or_default(|f| f.to_lowercase().collect::<String>() + c.as_str())
}
