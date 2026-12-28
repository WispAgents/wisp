//! Edit in Design mode, for an app an agent made and kept in My Stuff: it runs, the task that made it shows it in its
//! Preview, and you point at what to change. That task gone, a new one is asked to read the app first.

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::link::{For, Then};
use crate::state::{App, Page};

/// What a new task is told about the app it will change.
fn asked(name: &str, id: &str) -> String {
    format!(
        "Update my My Stuff app \"{name}\" (id {id}). Read its files with wisp_stuff id={id} and tell me in one line what it is, then wait: my notes come from Design mode. After each change save it with wisp_save id={id} and reload the preview (wisp_preview action=reload)."
    )
}

/// Over notes made on a kept app: where its files are, and how a change is kept.
#[must_use]
pub fn lead(row: &Value) -> String {
    let p = row.get("preview").unwrap_or(&Value::Null);
    let (id, name) = (s(p, "stuff"), s(p, "label"));
    if id.is_empty() {
        return String::new();
    }
    let name = if name.is_empty() { id } else { name };
    format!(
        "These are on the My Stuff app \"{name}\" (id {id}): read its files with wisp_stuff id={id}, change them, save with wisp_save id={id}, then wisp_preview action=reload."
    )
}

/// The path of the page an app's address opens on.
fn path_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |x| x.1);
    rest.find('/').map_or_else(|| "/".to_owned(), |i| rest[i..].to_owned())
}

impl App {
    /// Whether an app can be edited by pointing at it here.
    pub fn may_design(&self) -> bool {
        crate::web::CAN && !self.narrow.get() && self.conf.get("terminal.design").and_then(|x| x.get("value")) != Some(&Value::Bool(false))
    }

    pub fn edit_app(&mut self, id: &str) {
        let Some(it) = self.thing(id) else { return };
        let name = [s(it, "title"), s(it, "name"), id].into_iter().find(|x| !x.is_empty()).unwrap_or_default().to_owned();
        let from = it.pointer("/from/session").and_then(Value::as_str).filter(|t| self.task(t).is_some()).map(str::to_owned);
        self.say(format!("Opening {name} to edit"));
        if let Some(task) = from {
            return self.show_app_in(&task, id, &name);
        }
        let mut a = json!({ "prompt": asked(&name, id), "scratch": true, "agent": self.pick.agent });
        for (k, v) in
            [("model", &self.pick.model), ("mode", &self.pick.mode), ("effort", &self.pick.effort), ("account", &self.pick.account)]
        {
            if !v.is_empty() {
                a[k] = json!(v);
            }
        }
        let id = id.to_owned();
        let made = Then::new(move |me: &mut Self, r: Result<Value, String>| match r {
            Ok(v) => me.show_app_in(s(&v, "id"), &id, &name),
            Err(e) => me.say(e),
        });
        self.say("Starting a task on it".to_owned());
        self.link.cmd("runtime.create", a, For::Then(made));
    }

    fn show_app_in(&mut self, task: &str, id: &str, name: &str) {
        let (task, id, name) = (task.to_owned(), id.to_owned(), name.to_owned());
        let args = json!({ "id": id });
        let runs = Then::new(move |me: &mut Self, r: Result<Value, String>| {
            let v = match r {
                Ok(v) => v,
                Err(e) => return me.say(e),
            };
            let a = json!({ "id": task, "port": v["port"], "path": path_of(s(&v, "url")), "label": name, "stuff": id });
            let shown = Then::new(move |me: &mut Self, r: Result<Value, String>| match r {
                Ok(_) => {
                    me.go(Page::Task(task));
                    if !me.designing() {
                        me.design();
                    }
                }
                Err(e) => me.say(e),
            });
            me.link.cmd("terminal.preview.attach", a, For::Then(shown));
        });
        self.link.cmd("stuff.launch", args, For::Then(runs));
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{lead, path_of};

    #[test]
    fn an_app_opens_on_its_own_page() {
        assert_eq!(path_of("http://localhost:4100/a/b?x=1"), "/a/b?x=1");
        assert_eq!(path_of("http://localhost:4100"), "/");
    }

    #[test]
    fn notes_on_a_kept_app_say_where_it_lives() {
        assert_eq!(lead(&json!({ "preview": { "attached": 3000 } })), "");
        let on = lead(&json!({ "preview": { "stuff": "a1", "label": "Timer" } }));
        assert!(on.starts_with("These are on the My Stuff app \"Timer\" (id a1)"), "{on}");
        let pin = crate::pins::Pin { n: 1, words: "Bigger".into(), on: json!({ "tag": "h1", "text": "Go" }), shot: None, sent: None };
        let sent = crate::pins::with_notes(&[pin], "localhost:4100", &on, "");
        assert!(sent.starts_with("<design-notes app=\"localhost:4100\">\nThese are on"), "{sent}");
        assert_eq!(crate::pins::notes_in(&sent).map(|x| x.0.len()), Some(1));
    }
}
