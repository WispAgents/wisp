//! Projects: adding a folder or a repo, changing one, and taking it out of the list.

use rune::{PointerPress, PopupItem, PopupMenu, Tx};
use serde_json::{Value, json};
use wisp_view::model::s;

use crate::desk::{Kind, Sheet, field, put};
use crate::link::For;
use crate::state::App;

/// The colours a project can have, as the wisp names them.
pub const COLORS: [&str; 9] = ["violet", "teal", "amber", "rose", "sky", "lime", "orange", "indigo", "slate"];

/// An address to clone, not a folder: `https://…`, `git@…`, or `owner/name`.
#[must_use]
pub fn is_repo(x: &str) -> bool {
    let short = |x: &str| x.split('/').count() == 2 && !x.starts_with(['.', '~', '/']) && !x.contains(char::is_whitespace);
    x.starts_with("https://") || x.starts_with("http://") || x.starts_with("git@") || x.starts_with("ssh://") || short(x)
}

impl App {
    /// What was declared under a name, as the wisp keeps it: asked for once connected, and after each change.
    pub fn declared(&self, kind: &str, name: &str) -> Option<&Value> {
        self.got(&format!("res:{kind}")).as_array()?.iter().find(|r| s(r, "name") == name)?.get("spec")
    }

    pub fn ask_declared(&mut self, kind: &str) {
        self.read(&format!("res:{kind}"), "resources.export", json!({ "kinds": [kind] }));
    }

    /// Declares something, or changes it.
    pub fn declare(&mut self, kind: &str, name: &str, spec: &Value, said: &str, again: &[&str]) {
        let mine = format!("res:{kind}");
        let mut keys = vec![mine.as_str()];
        keys.extend(again);
        self.act("resources.apply", json!({ "resources": [{ "kind": kind, "name": name, "spec": spec }], "trust": true }), said, &keys);
    }

    pub fn undeclare(&mut self, kind: &str, name: &str, said: &str, again: &[&str]) {
        let mine = format!("res:{kind}");
        let mut keys = vec![mine.as_str()];
        keys.extend(again);
        self.act("resources.apply", json!({ "resources": [], "destroy": [format!("{kind}.{name}")] }), said, &keys);
    }

    /// A new task in this project.
    pub fn new_in(&mut self, name: &str, tx: &mut Tx) {
        self.go(crate::state::Page::New);
        name.clone_into(&mut self.pick.project);
        self.picked = true;
        tx.focus("prompt", false);
    }

    pub fn project_menu(&mut self, name: &str, at: PointerPress, tx: &mut Tx) {
        self.pop = None;
        let me = name.to_owned();
        let ways = |m: PopupMenu| {
            m.item(PopupItem::new("up", "Move up").enabled(self.project_by(name, false).is_some()))
                .item(PopupItem::new("down", "Move down").enabled(self.project_by(name, true).is_some()))
        };
        // a folder that only its tasks name has a place in the list and nothing else to change
        if !self.projects().list.iter().any(|p| p.id == name) {
            return tx.popup_menu(ways(PopupMenu::new()), at, move |s: &mut Self, picked, _| {
                if let Some(way) = picked {
                    s.shift_project(&me, way == "down");
                }
            });
        }
        let m = PopupMenu::new()
            .item(PopupItem::new("new", "New task in it"))
            .separator()
            .item(PopupItem::new("repo", "What agents did here"))
            .item(PopupItem::new("edit", "Edit\u{2026}"))
            .item(PopupItem::new("rename", "Rename\u{2026}"))
            .item(PopupItem::new("editor", self.editor().map_or_else(|| "Copy its path".to_owned(), |n| format!("Open in {n}"))))
            .item(PopupItem::new("folder", "Show its folder"))
            .item(PopupItem::new("copy", "Copy its path"))
            .separator();
        let m = ways(m).separator().item(PopupItem::new("remove", "Remove from wisp\u{2026}").destructive(true));
        tx.popup_menu(m, at, move |s: &mut Self, picked, tx| {
            let path = s.projects().list.iter().find(|p| p.id == me).map_or_else(String::new, |p| p.path.clone());
            match picked {
                Some("new") => s.new_in(&me, tx),
                Some(way @ ("up" | "down")) => s.shift_project(&me, way == "down"),
                Some("edit") => s.edit_project(&me, tx),
                Some("rename") => s.rename_project(&me, tx),
                Some("repo") => s.go(crate::state::Page::Repo(me)),
                Some("folder") => s.reveal(&path, tx),
                Some("editor") => s.edit_at(&path, 0, tx),
                Some("copy") => s.copied(path, "its path", tx),
                Some("remove") => {
                    let me = me.clone();
                    s.sure(
                        &format!("Remove {me} from wisp?"),
                        "Its folder and its tasks stay as they are. You can add it again.",
                        "Remove",
                        move |s| s.undeclare("project", &me, "Removed", &[]),
                    );
                }
                _ => {}
            }
        });
    }

    /// Another name for a project; its folder keeps its own, and what names it here follows.
    fn rename_project(&mut self, name: &str, tx: &mut Tx) {
        let was = name.to_owned();
        let sheet = Sheet::new(&format!("Rename {name}"), "Rename", move |s, v| {
            let to = self::s(&v, "to").trim().to_owned();
            if to == was {
                s.sheet = None;
                return;
            }
            if s.projects().list.iter().any(|p| p.id == to) {
                if let Some(x) = &mut s.sheet {
                    x.bad = format!("There's already a project called {to}.");
                }
                return;
            }
            if s.pick.project == was {
                to.clone_into(&mut s.pick.project);
            }
            // the order you dragged them into names them: the new name takes the old one's place
            let order = s.conf(crate::order::PROJECTS).as_array().cloned().unwrap_or_default();
            if order.iter().any(|x| x.as_str() == Some(was.as_str())) {
                let next: Vec<Value> = order.into_iter().map(|x| if x.as_str() == Some(was.as_str()) { json!(to) } else { x }).collect();
                s.set(crate::order::PROJECTS, &json!(next));
            }
            s.act("resources.rename", json!({ "kind": "project", "from": was, "to": to }), "Renamed", &["res:"]);
        })
        .note("Its folder keeps its name. What names the project here follows.")
        .with(field("to", "Name", Kind::Line).is(name).must());
        self.open_sheet(sheet, tx);
    }

    pub fn edit_project(&mut self, name: &str, tx: &mut Tx) {
        let spec = self.declared("project", name).cloned().unwrap_or_else(|| json!({}));
        let get = |p: &str| spec.pointer(p).and_then(Value::as_str).unwrap_or_default().to_owned();
        let list = |k: &str| {
            let v = spec.get(k).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
            v.collect::<Vec<_>>().join("\n")
        };
        let colors = COLORS.map(|c| (c.to_owned(), crate::settings::capital(c))).to_vec();
        let own = match spec.pointer("/worktree/enabled").and_then(Value::as_bool) {
            Some(true) => "yes",
            Some(false) => "no",
            None => "",
        };
        let mut agents = vec![(String::new(), "Any".to_owned())];
        agents.extend(self.agents.iter().map(|a| (a.id.clone(), a.name.clone())));
        let (old, was) = (spec.clone(), name.to_owned());
        let sheet = Sheet::new(&format!("Edit {name}"), "Save", move |s, v| {
            let mut spec = old.clone();
            for k in ["test", "instructions", "setup", "run", "agent"] {
                if let Some(o) = spec.as_object_mut() {
                    o.remove(k);
                }
                if let Some(x) = v.get(k) {
                    put(&mut spec, k, x.clone());
                }
            }
            put(&mut spec, "color", v.get("color").cloned().unwrap_or(Value::Null));
            match self::s(&v, "own") {
                "yes" => put(&mut spec, "worktree.enabled", json!(true)),
                "no" => put(&mut spec, "worktree.enabled", json!(false)),
                _ => {
                    if let Some(w) = spec.get_mut("worktree").and_then(Value::as_object_mut) {
                        w.remove("enabled");
                    }
                }
            }
            if let Some(o) = spec.as_object_mut() {
                o.retain(|_, v| !v.is_null());
            }
            s.declare("project", &was, &spec, "Saved", &[]);
        })
        .note(crate::compose::tilde(&get("/path")))
        .with(field("color", "Colour", Kind::Pick(colors)).is(&get("/color")))
        .with(field("agent", "Its agent", Kind::Pick(agents)).is(&get("/agent")))
        .with(
            field(
                "own",
                "A worktree for each task",
                Kind::Pick([("", "As in Settings"), ("yes", "Yes"), ("no", "No")].map(|x| (x.0.to_owned(), x.1.to_owned())).to_vec()),
            )
            .is(own),
        )
        .with(field("test", "Runs its tests", Kind::Line).hint("npm test").is(&get("/test")))
        .with(field("run", "Starts it", Kind::List).hint("npm run dev").is(&list("run")))
        .with(field("setup", "Runs in a new worktree first", Kind::List).hint("npm ci").is(&list("setup")))
        .with(field("instructions", "Every task in it is told", Kind::Area).hint("Use pnpm, not npm").is(&get("/instructions")));
        self.open_sheet(sheet, tx);
    }

    /// What a command that made something leads to.
    pub fn after(&mut self, cmd: &str, v: &Value) {
        match cmd {
            "grid-client.signin" => self.grid_began(v),
            "plugins.setEnabled" | "plugins.install" | "plugins.uninstall" | "plugins.trust" => {
                self.read_worn();
                self.link.cmd("settings.list", json!({}), For::Settings);
                self.open_pieces();
            }
            "connectors.signin" => self.visit = Some(s(v, "url").to_owned()).filter(|u| !u.is_empty()),
            "channels.extra" => {
                self.clip = serde_json::to_string_pretty(v).ok();
                self.say("Copied. Paste it as JSON".to_owned());
            }
            "grid-client.keysCreate" => {
                let key = s(v, "key").to_owned();
                self.sheet = Some(
                    crate::desk::Sheet::new(&format!("{} is ready", s(v, "name")), "Copy it", |s, _| {
                        s.clip = s.sheet.as_ref().map(|x| x.code.clone());
                        s.say("Copied".to_owned());
                    })
                    .note("Copy it now. It isn't shown again.")
                    .code(key),
                );
            }
            "channels.test" => {
                let bad = v.as_array().into_iter().flatten().chain(std::iter::once(v)).find(|x| s(x, "outcome") == "failed");
                let words = bad.map_or_else(|| "Sent. Look at your phone".to_owned(), |x| format!("It didn't go out: {}", s(x, "error")));
                self.say(words);
            }
            "automations.task.run" | "workflows.run" | "runtime.create" if !s(v, "id").is_empty() => {
                self.go(crate::state::Page::Task(s(v, "id").to_owned()));
            }
            "grid-client.hooksCreate" => {
                self.clip = Some(s(v, "url").to_owned());
                self.say("Copied. It isn't shown again".to_owned());
            }
            _ => {}
        }
        self.after_crew(cmd, v);
        if cmd == "accounts.login.start" {
            self.login_began();
        }
        if let (true, Some((a, c))) = (cmd == "accounts.add", self.adding.take()) {
            self.sign_in(&a, &c);
        }
        if matches!(cmd, "accounts.install" | "accounts.upgrade" | "accounts.recheck") {
            self.link.cmd("runtime.agents", json!({}), For::Agents);
        }
        if matches!(cmd, "runtime.projectAdd" | "git.clone") {
            let name = s(v, "name");
            if !name.is_empty() {
                name.clone_into(&mut self.pick.project);
                self.picked = true;
                self.say(format!("{name} is ready"));
            }
        }
    }

    pub fn set_mode(&mut self, id: Option<&str>, mode: &str) {
        if let Some(id) = id.filter(|id| crate::beside::about(id).is_some()) {
            let run = self.run_of(id);
            self.runs.insert(id.to_owned(), crate::state::Pick { mode: mode.to_owned(), ..run });
        } else if let Some(id) = id {
            let Some(was) = self.task(id).cloned() else { return };
            self.set_row(id, "mode", json!(mode));
            self.on(id).cmd("runtime.setMode", json!({ "id": id, "mode": mode }), For::Moved(id.to_owned(), Box::new(was)));
        } else {
            mode.clone_into(&mut self.pick.mode);
            self.keep_pick();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::is_repo;

    #[test]
    fn a_repo_is_told_from_a_folder() {
        for x in ["https://github.com/a/b", "git@github.com:a/b.git", "acme/shop"] {
            assert!(is_repo(x), "{x}");
        }
        for x in ["~/code/shop", "/tmp/a", "./a/b", "shop"] {
            assert!(!is_repo(x), "{x}");
        }
    }
}
