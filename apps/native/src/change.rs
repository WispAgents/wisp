//! Asking wisp to change itself (ADR-0230): the page that asks, the task that makes it, and what it hands back: a plugin
//! of yours, tried in this window before it's kept. Also what the plugins that are on add to the app: their looks, their
//! pages in the sidebar and their buttons on a task.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::link::{For, Then};
use crate::state::{App, Page};

/// What to ask for, for someone who wonders what can be asked.
pub const IDEAS: [&str; 3] = [
    "Deep blue in the evening, with roomier rows",
    "A page with what is running now, and a button for it on every task",
    "Hide Automations and put My Stuff first",
];

#[derive(Default)]
pub struct Change {
    /// the page that starts tasks asks for a change to wisp instead
    pub asking: bool,
    /// what the plugins that are on do to how it looks (`plugins.styles`), and what they draw (`plugins.ui`)
    pub styles: Value,
    pub drawn: Vec<Value>,
    /// each change as its folder has it, with when its task last moved: it's read again after that
    pub offers: BTreeMap<String, (String, Option<Result<Value, String>>)>,
    /// the one being tried here
    pub tried: Option<Value>,
    /// the task whose agent made it: what its pages read is that task's computer's
    pub by: String,
    /// how many of the plugins' buttons a task's header had room for: the others are in its menu
    pub fits: std::cell::Cell<usize>,
    /// the same of a prompt box, and of the one beside: the others are in its + menu
    pub in_box: [std::cell::Cell<usize>; 2],
    /// the icons those buttons brought, by their path; none for one that can't be drawn
    pub icons: std::cell::RefCell<BTreeMap<String, Option<rune::OwnedIcon>>>,
    /// being kept or turned off
    pub busy: bool,
    /// the button pressed on a task: what it shows is open
    pub open: Option<String>,
    /// what each section of New task drew last, with the code that did
    pub drew: BTreeMap<String, (String, crate::piece::Node)>,
    /// how far down New task is
    pub down: f32,
}

impl App {
    /// The first page asks what to change in wisp.
    pub fn ask_change(&mut self) {
        self.go(Page::New);
        self.change.asking = true;
        self.home_pieces();
    }

    /// The first page starts plain tasks again.
    pub fn ask_task(&mut self) {
        self.change.asking = false;
        self.home_pieces();
    }

    /// Whether this is asked of wisp itself, and in what words.
    #[must_use]
    pub fn for_wisp<'a>(&self, text: &'a str) -> Option<&'a str> {
        let said = ["/wisp", "/plugin"].iter().find_map(|w| text.strip_prefix(w)).filter(|r| r.starts_with(char::is_whitespace));
        let words = said.or_else(|| (self.change.asking && self.page == Page::New).then_some(text))?.trim();
        (!words.is_empty()).then_some(words)
    }

    /// A task whose agent makes the change. What it's told about how is the wisp's to say: every way in only marks it.
    #[must_use]
    pub fn as_change(&self, text: &str) -> Value {
        let mut a = json!({ "prompt": text, "ext": { "wisp.plugins": { "kind": "cast" } } });
        for (k, v) in [("agent", &self.pick.agent), ("model", &self.pick.model), ("mode", &self.pick.mode), ("effort", &self.pick.effort)] {
            if !v.is_empty() {
                a[k] = json!(v);
            }
        }
        a
    }

    fn stamp(&self, task: &str) -> String {
        self.task(task).map_or_else(String::new, |t| format!("{} {}", s(t, "state"), s(t, "turnCount")))
    }

    /// The card of a change is in sight: what it would do is read, once for each time its task moves.
    pub fn need_offer(&mut self, task: &str, plugin: &str) {
        let stamp = self.stamp(task);
        if self.change.offers.get(plugin).is_some_and(|o| o.0 == stamp) {
            return;
        }
        let was = self.change.offers.remove(plugin).and_then(|o| o.1);
        self.change.offers.insert(plugin.to_owned(), (stamp, was));
        let id = plugin.to_owned();
        let then = Then::new(move |a: &mut Self, r: Result<Value, String>| {
            // what's being tried follows its agent
            if let Ok(v) = &r
                && a.change.tried.as_ref().is_some_and(|t| s(t, "id") == id && t != v)
            {
                a.change.tried = Some(v.clone());
                a.dress();
            }
            if let Some(o) = a.change.offers.get_mut(&id) {
                o.1 = Some(r);
            }
        });
        self.on(task).cmd("plugins.offer", json!({ "id": plugin }), For::Then(then));
    }

    /// Worn by this window alone, until it's kept or undone.
    pub fn try_change(&mut self, task: &str, offer: Option<Value>) {
        task.clone_into(&mut self.change.by);
        let left = self.change.tried.take().is_some() && matches!(self.page, Page::Piece(_));
        self.shut_box();
        self.change.tried = offer;
        self.change.open = None;
        if left {
            // back to where it's offered
            self.go(if self.task(task).is_some() { Page::Task(task.to_owned()) } else { Page::New });
        }
        self.dress();
    }

    /// Switched on, on every device; or off again.
    pub fn keep_change(&mut self, task: &str, plugin: &str, on: bool) {
        if std::mem::replace(&mut self.change.busy, true) {
            return;
        }
        let id = plugin.to_owned();
        // what's kept is what the card said, and only that
        let shown = self.change.tried.as_ref().filter(|t| s(t, "id") == id).or_else(|| {
            let o = self.change.offers.get(&id)?;
            o.1.as_ref()?.as_ref().ok()
        });
        let mut args = json!({ "id": id, "enabled": on });
        if let Some(m) = shown.map(|o| s(o, "mark")).filter(|m| on && !m.is_empty()) {
            args["mark"] = json!(m);
        }
        let then = Then::new(move |a: &mut Self, r: Result<Value, String>| {
            a.change.busy = false;
            match r {
                Ok(_) => {
                    // the look stays on while the kept one is read
                    if on && let Some(l) = a.change.tried.take().and_then(|t| t.get("look").cloned()) {
                        let more = json!([{ "plugin": id, "look": l }]);
                        match &mut a.change.styles {
                            Value::Array(v) => v.extend(more.as_array().cloned().unwrap_or_default()),
                            other => *other = more,
                        }
                    }
                    a.change.offers.remove(&id);
                    a.read_worn();
                }
                Err(e) => {
                    a.change.offers.remove(&id);
                    a.refused(e);
                }
            }
        });
        self.on(task).cmd("plugins.setEnabled", args, For::Then(then));
    }

    /// Its agent is told what stops it being kept.
    pub fn fix_change(&mut self, task: &str, wrong: &[String]) {
        let list = wrong.iter().map(|w| format!("- {w}")).collect::<Vec<_>>().join("\n");
        let text = format!("The change can't be kept yet. Fix this, then show it again:\n\n{list}");
        self.set_going(task, "runtime.followUp", json!({ "id": task, "text": text }));
    }

    /// The task that made what this page or button is from, while it's only tried.
    #[must_use]
    pub fn tried_piece(&self, id: &str) -> Option<&Value> {
        self.change.tried.as_ref().filter(|t| t.get("ui").and_then(Value::as_array).into_iter().flatten().any(|u| s(u, "id") == id))
    }

    /// What plugins draw in a place, the tried one's among them, where it'll be once it's kept.
    pub fn pieces_in<'a>(&'a self, place: &'a str) -> impl Iterator<Item = &'a Value> + use<'a> {
        let tried = self.change.tried.as_ref();
        let own = tried.map_or("", |t| s(t, "id"));
        let kept = self.change.drawn.iter().filter(move |u| s(u, "plugin") != own);
        let new = tried.and_then(|t| t.get("ui")).and_then(Value::as_array).into_iter().flatten();
        let mut all: Vec<_> = kept.chain(new).filter(|u| s(u, "place") == place).collect();
        all.sort_by_key(|u| s(u, "plugin"));
        all.into_iter()
    }

    /// A page or a button's card is opened: its code starts. `task`: whose button it is.
    pub fn start_piece(&mut self, id: &str, task: Option<&str>) {
        self.pieces.clear();
        if !crate::web::APPS {
            return;
        }
        let trying = self.tried_piece(id).is_some();
        let Some(u) = ["shell.side", "shell.toolbar"].iter().find_map(|p| self.pieces_in(p).find(|u| s(u, "id") == id)).cloned() else {
            return;
        };
        let about = task.and_then(|t| self.task(t)).map(about);
        self.pieces.push(crate::piece::Piece::of(&u, trying, about));
    }

    pub fn press_piece(&mut self, id: &str, task: &str) {
        if self.change.open.take().as_deref() == Some(id) {
            self.pieces.clear();
            return;
        }
        self.start_piece(id, Some(task));
        self.change.open = Some(id.to_owned());
    }
}

/// The task a button is on, as its code is told.
#[must_use]
pub fn about(t: &Value) -> Value {
    json!({ "id": s(t, "id"), "title": s(t, "title"), "project": s(t, "project"), "branch": s(t, "branch"), "folder": s(t, "cwd") })
}

/// Whether a place shows in the sidebar, and which comes first, as the looks that are worn say.
#[must_use]
pub fn placed<'a>(all: &[&'a str], hide: &[String], order: &[String]) -> Vec<&'a str> {
    let mut left: Vec<&str> = all.iter().copied().filter(|p| !hide.iter().any(|h| h == p)).collect();
    left.sort_by_key(|p| order.iter().position(|o| o == p).unwrap_or(order.len()));
    left
}

#[cfg(test)]
mod tests {
    use super::placed;

    #[test]
    fn places_go_where_the_look_says_and_the_rest_keep_their_order() {
        let all = ["crew", "automations", "stuff", "later"];
        let own = |x: &[&str]| x.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
        assert_eq!(placed(&all, &[], &[]), all);
        assert_eq!(placed(&all, &own(&["automations"]), &own(&["stuff"])), ["stuff", "crew", "later"]);
    }
}
