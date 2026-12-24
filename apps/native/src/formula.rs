//! A task that starts from a file: a formula (`wisp.yml`) goes with it, a task file (`x.task.yml`) also fills the
//! prompt and what it runs on. The wisp reads it; nothing is changed by picking one.

use rune::{TextEdit, Tx};
use serde_json::{Map, Value, json};
use wisp_view::model::s;

use crate::state::App;

/// What a task file may say of the task, sent as it came.
const FIELDS: [&str; 11] = ["agent", "model", "effort", "mode", "goal", "steps", "connectors", "crew", "notes", "worktree", "title"];

/// The file picked: its name, and what it adds to the new task.
#[derive(Debug, Clone, PartialEq)]
pub struct FromFile {
    pub name: String,
    pub adds: Map<String, Value>,
}

/// What a reading of the file comes to, and the prompt a task file has.
#[must_use]
pub fn taken(name: &str, v: &Value) -> (FromFile, Option<String>) {
    let mut adds = Map::new();
    if let Some(o) = v.get("overlay").filter(|o| o.as_object().is_some_and(|o| !o.is_empty())) {
        adds.insert("formula".to_owned(), o.clone());
    }
    let task = v.get("task").cloned().unwrap_or_default();
    for k in FIELDS {
        if let Some(x) = task.get(k).filter(|x| !x.is_null() && x.as_str() != Some("")) {
            adds.insert(k.to_owned(), x.clone());
        }
    }
    let prompt = Some(s(&task, "prompt").to_owned()).filter(|p| !p.trim().is_empty());
    (FromFile { name: name.to_owned(), adds }, prompt)
}

impl App {
    pub fn pick_formula(&mut self, tx: &mut Tx) {
        self.pop = None;
        let o = rune::FileDialogOptions::default().filter("wisp files", &["yml", "yaml", "json", "toml"]);
        crate::pick::files(tx, o, |s, mut l, _| {
            l.truncate(1);
            s.words_of(l, |s, l| match l.first() {
                Some((name, words)) => s.formula_of(name, words),
                None => s.say("That file isn't text".to_owned()),
            });
        });
    }

    pub fn formula_from(&mut self, path: &std::path::Path) {
        let name = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        match std::fs::read_to_string(path) {
            Ok(text) => self.formula_of(&name, &text),
            Err(_) => self.say(format!("{name} couldn't be read")),
        }
    }

    pub fn formula_of(&mut self, name: &str, text: &str) {
        let name = name.to_owned();
        let mut args = json!({ "text": text, "name": name });
        if let Some(p) = self.projects().list.iter().find(|p| p.id == self.pick.project).filter(|p| !p.path.is_empty()) {
            args["cwd"] = json!(p.path);
        }
        let done = crate::link::Then::new(move |me: &mut Self, r: Result<Value, String>| match r {
            Err(e) => me.say(e),
            Ok(v) => {
                let bad: Vec<&str> = crate::member::all(&v, "problems").iter().filter_map(Value::as_str).collect();
                if !bad.is_empty() {
                    return me.say(bad.join(". "));
                }
                let (mut file, prompt) = taken(&name, &v);
                // what it runs on shows where picks show, and can be changed there
                let mut take = |k: &str| file.adds.remove(k).and_then(|x| x.as_str().map(str::to_owned));
                let (agent, model, effort, mode) = (take("agent"), take("model"), take("effort"), take("mode"));
                if agent.is_some() || model.is_some() || effort.is_some() {
                    let a = agent.unwrap_or_else(|| me.pick.agent.clone());
                    me.run_once(&a, &model.unwrap_or_default(), &effort.unwrap_or_default());
                }
                if let Some(m) = mode {
                    me.pick.mode = m;
                }
                me.extra.file = Some(file);
                if let (Some(p), Some(d)) = (prompt, me.draft()) {
                    *d = TextEdit::new(p);
                }
            }
        });
        self.there().cmd("resources.overlay", args, crate::link::For::Then(done));
    }
}

#[cfg(test)]
mod tests {
    use super::taken;
    use serde_json::json;

    #[test]
    fn a_task_file_fills_the_task_and_a_formula_only_goes_with_it() {
        let v = json!({ "overlay": { "crew": [] }, "task": { "prompt": "Fix it", "agent": "codex", "model": "", "cwd": "/x", "worktree": false } });
        let (f, p) = taken("fix.task.yml", &v);
        assert_eq!(p.as_deref(), Some("Fix it"));
        let keys: Vec<&str> = f.adds.keys().map(String::as_str).collect();
        assert_eq!(keys, ["agent", "formula", "worktree"]);
        let (f, p) = taken("wisp.yml", &json!({ "overlay": {} }));
        assert!(p.is_none() && f.adds.is_empty());
    }
}
