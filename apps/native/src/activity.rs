//! The Activity panel's facts: what a task's answers gave you, newest first, and the servers it has up. The panel is a
//! slim list beside the conversation; everything in it opens the thing itself.

use rune::{ScrollAnchor, Tx};
use serde_json::Value;
use wisp_view::model::s;

use crate::state::{App, Turn};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Picture,
    Film,
    Doc,
    Page,
    /// something in My Stuff
    Thing,
}

/// One thing an answer gave you.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    pub kind: Kind,
    pub name: String,
    /// its file, its address or its id
    pub at: String,
    /// the answer it's in
    pub turn: String,
}

fn one(b: &Value, turn: &str) -> Option<Made> {
    let last = |p: &str| p.trim_end_matches('/').rsplit('/').next().unwrap_or(p).to_owned();
    let first = |all: &[&str]| all.iter().find(|x| !x.trim().is_empty()).map_or_else(String::new, |x| x.trim().to_owned());
    let file = first(&[s(b, "source"), s(b, "path")]);
    let (kind, at, name) = match s(b, "type") {
        "image" => (Kind::Picture, s(b, "path"), first(&[s(b, "caption"), &last(&file)])),
        "video" => (Kind::Film, s(b, "path"), first(&[s(b, "caption"), &last(&file)])),
        "doc" => (Kind::Doc, s(b, "path"), first(&[s(b, "title"), &last(&file)])),
        "preview" => (Kind::Page, s(b, "url"), first(&[s(b, "title"), crate::here::short(s(b, "url"))])),
        "stuff" => (Kind::Thing, s(b, "id"), String::new()),
        _ => return None,
    };
    (!at.is_empty()).then(|| Made { kind, name, at: at.to_owned(), turn: turn.to_owned() })
}

/// What the answers hold, the newest first; one shown again is where it was shown last.
#[must_use]
pub fn made(turns: &[Turn]) -> Vec<Made> {
    of(turns.iter().rev().map(|t| (t.id.as_str(), t.blocks.as_slice())))
}

fn of<'a>(turns: impl Iterator<Item = (&'a str, &'a [Value])>) -> Vec<Made> {
    let mut seen = std::collections::HashSet::new();
    let all = turns.flat_map(|(id, blocks)| blocks.iter().filter_map(move |b| one(b, id)));
    all.filter(|m| seen.insert(m.at.clone())).collect()
}

/// A stretch of the task one agent had: until another took over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stint {
    pub agent: String,
    /// what it ran on, in the order it did
    pub models: Vec<String>,
    /// when it began, 0 when that isn't known
    pub at: i64,
    pub messages: i64,
    /// what its answers took together, in ms
    pub took: i64,
    /// the message it began with
    pub turn: String,
}

/// Who had the task, in order. The same agent on another model is still the same stretch.
#[must_use]
pub fn stints(turns: &[Turn]) -> Vec<Stint> {
    let mut all: Vec<Stint> = Vec::new();
    for t in turns.iter().filter(|t| !t.by.agent.is_empty()) {
        if all.last().is_none_or(|x| x.agent != t.by.agent) {
            let (agent, turn) = (t.by.agent.clone(), t.id.clone());
            all.push(Stint { agent, models: Vec::new(), at: t.by.at, messages: 0, took: 0, turn });
        }
        let Some(x) = all.last_mut() else { continue };
        x.messages += 1;
        x.took += t.took.unwrap_or(0);
        if !t.by.model.is_empty() && !x.models.contains(&t.by.model) {
            x.models.push(t.by.model.clone());
        }
    }
    all
}

/// A server of the task's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    pub pid: i64,
    pub port: u16,
    pub command: String,
    pub since: i64,
}

/// Its part of `machine.read`'s servers, one a port. An older wisp doesn't say.
#[must_use]
pub fn servers(m: &Value, id: &str) -> Vec<Server> {
    let mut all: Vec<Server> = m
        .get("servers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|x| s(x, "task") == id)
        .filter_map(|x| {
            let n = |k: &str| x.get(k).and_then(Value::as_i64);
            Some(Server {
                pid: n("pid")?,
                port: u16::try_from(n("port")?).ok()?,
                command: s(x, "command").to_owned(),
                since: n("since").unwrap_or(0),
            })
        })
        .collect();
    all.sort_by_key(|x| (x.port, x.pid));
    all.dedup_by_key(|x| x.port);
    all
}

/// What a command is called: the script it runs, else the program.
#[must_use]
pub fn called(command: &str) -> String {
    let last = |w: &str| w.rsplit('/').next().unwrap_or(w).to_owned();
    let mut words = command.split_whitespace();
    let program = last(words.next().unwrap_or(command));
    let runs = ["node", "python", "python3", "Python", "ruby", "bun", "deno", "sh", "bash", "zsh"].contains(&program.as_str());
    let rest: Vec<&str> = words.collect();
    if let Some(m) = rest.iter().position(|w| *w == "-m").and_then(|i| rest.get(i + 1)) {
        return (*m).to_owned();
    }
    rest.into_iter().find(|w| runs && !w.starts_with('-')).map_or(program, last)
}

impl App {
    /// The list button in the header: Activity beside the conversation, or away. The panel stays as it is.
    pub fn toggle_activity(&mut self) {
        self.panel.activity = !self.panel.activity;
        // on a phone it covers the task: a page running in an answer would go on drawing with nobody to see it
        if self.panel.activity && self.narrow.get() {
            self.covers.end();
            self.end_mini();
        }
        self.keep();
    }

    /// Opens something an answer gave you.
    pub fn open_made(&mut self, m: &Made, tx: &mut Tx) {
        let id = self.draft_key().to_owned();
        match m.kind {
            Kind::Picture => {
                let key = crate::pics::file_of(&id, &m.at);
                self.want_pic(&key);
                self.zoom = Some(key);
            }
            Kind::Film => {
                let url = self.on(&id).address(&crate::pics::file_of(&id, &m.at));
                self.watch_film(&url, &m.name);
            }
            Kind::Page if self.show_page(&m.at) => {}
            Kind::Page if m.at.starts_with("http") => self.go_out(&id, &m.at),
            Kind::Thing if self.thing(&m.at).is_some() => self.open_thing(&m.at),
            Kind::Doc => {
                let is = |b: &&Value| s(b, "type") == "doc" && s(b, "path") == m.at;
                let b = self.turns_of(&id).iter().find(|t| t.id == m.turn).and_then(|t| t.blocks.iter().find(is)).cloned();
                match b {
                    Some(b) => self.read_doc(&id, &b, tx),
                    None => self.to_answer(&m.turn, tx),
                }
            }
            _ => self.to_answer(&m.turn, tx),
        }
    }

    /// The conversation where this answer is.
    pub fn to_answer(&mut self, turn: &str, tx: &mut Tx) {
        // the panel has the page to itself: the conversation comes back first
        if self.narrow.get() {
            self.show(None);
            self.panel.activity = false;
        }
        self.spot.still = true;
        tx.scroll_to_anchor(ScrollAnchor::from_viewport_offset(turn, 16.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn what_was_made_is_there_once_and_the_newest_first() {
        let old = [json!({ "type": "image", "path": "a.png" }), json!({ "type": "doc", "path": "docs/plan.md", "title": "The plan" })];
        let new = [json!({ "type": "markdown", "text": "x" }), json!({ "type": "image", "path": "a.png", "caption": "Now" })];
        let all = of([("t2", &new[..]), ("t1", &old[..])].into_iter());
        let said: Vec<_> = all.iter().map(|m| (m.kind, m.name.as_str(), m.turn.as_str())).collect();
        assert_eq!(said, [(Kind::Picture, "Now", "t2"), (Kind::Doc, "The plan", "t1")]);
    }

    #[test]
    fn a_task_s_servers_are_its_own_one_a_port() {
        let one = |t: &str, pid: i64, port: i64| json!({ "task": t, "pid": pid, "port": port, "command": "node a.js", "since": 1 });
        let m = json!({ "servers": [one("a", 2, 5173), one("a", 3, 5173), one("b", 4, 80), one("a", 5, 80)] });
        assert_eq!(servers(&m, "a").iter().map(|x| (x.port, x.pid)).collect::<Vec<_>>(), [(80, 5), (5173, 2)]);
        assert_eq!(servers(&json!({}), "a"), []);
    }

    #[test]
    fn a_server_is_called_by_what_it_runs() {
        let all = ["python3 -m http.server 80", "/usr/bin/node --watch /x/dev.js", "/opt/caddy run", "node"].map(called);
        assert_eq!(all, ["http.server", "dev.js", "caddy", "node"]);
    }
}
