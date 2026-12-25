//! The panel's further tabs (ADR-0240): a task's second shell or preview, and those after it. The first of each is
//! always there; these come from the + and go with their ×. The wisp knows them as `<task>~2`, `<task>~3`…

use serde_json::{Value, json};

use crate::link::For;
use crate::panel::Tab;
use crate::preview::Preview;
use crate::state::{App, Page};
use crate::web::Web;

/// How many of one kind a task has at most: each is a program or a page kept open.
const MOST: u32 = 9;

/// One more shell or preview of a task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct More {
    pub tab: Tab,
    /// which of its kind, after the first, which is 0
    pub nth: u32,
    /// a preview of another server than the task's: its port there
    pub port: Option<u16>,
    /// the page it was on
    pub path: String,
}

/// What the wisp calls it.
#[must_use]
pub fn id_of(task: &str, nth: u32) -> String {
    if nth == 0 { task.to_owned() } else { format!("{task}~{}", nth + 1) }
}

/// What its tab says.
#[must_use]
pub fn name(tab: Tab, nth: u32) -> String {
    let kind = if tab == Tab::Shell { "Shell" } else { "Preview" };
    if nth == 0 { kind.to_owned() } else { format!("{kind} {}", nth + 1) }
}

/// The first number free: closing the second and opening one more gives the second again.
fn free(list: &[More], tab: Tab) -> Option<u32> {
    (1..MOST).find(|n| !list.iter().any(|m| m.tab == tab && m.nth == *n))
}

impl App {
    /// The open task's further tabs, in the order they were opened.
    #[must_use]
    pub fn more_tabs(&self, task: &str) -> &[More] {
        self.more.get(task).map_or(&[], Vec::as_slice)
    }

    /// Which of its kind is open now; the first when another kind is.
    #[must_use]
    pub fn nth(&self, tab: Tab) -> u32 {
        if self.panel.tab == Some(tab) { self.panel.nth } else { 0 }
    }

    /// One more shell or preview beside the task, open at once.
    pub fn open_more(&mut self, tab: Tab) {
        let Page::Task(id) = self.page.clone() else { return };
        let list = self.more.entry(id).or_default();
        let Some(nth) = free(list, tab) else {
            return self.say(format!("{MOST} at once is the most: close one first"));
        };
        list.push(More { tab, nth, port: None, path: String::new() });
        self.show_nth(tab, nth);
        self.keep();
    }

    /// Closes one of them: its shell ends, its page goes. The one that was open gives way to the first of its kind.
    pub fn close_more(&mut self, tab: Tab, nth: u32) {
        let Page::Task(id) = self.page.clone() else { return };
        let at = id_of(&id, nth);
        if tab == Tab::Shell {
            self.on(&id).cmd("terminal.close", json!({ "kind": "shell", "id": at }), For::Quiet);
        }
        let of = self.more.entry(id.clone()).or_default();
        let had = of.iter().any(|m| m.tab == tab && m.nth == nth && m.port.is_some());
        of.retain(|m| m.tab != tab || m.nth != nth);
        if of.is_empty() {
            self.more.remove(&id);
        }
        if had {
            self.on(&id).cmd("terminal.preview.attach", json!({ "id": at, "port": 0 }), For::Quiet);
        }
        if self.panel.tab == Some(tab) && self.panel.nth == nth {
            self.show_nth(tab, 0);
        }
        if tab == Tab::Preview {
            self.pages.retain(|(p, _)| p.nth != nth);
            if self.preview.task == id && self.preview.nth == nth {
                (self.preview, self.web) = (Preview::default(), None);
            }
        } else if self.shell.as_ref().is_some_and(|t| t.task == id && t.nth == nth) {
            self.shell = None;
        }
        self.keep();
    }

    /// The preview that's open is this one: the other is put by with its page as it is, and this one is taken up again.
    pub fn turn_preview(&mut self, id: &str, nth: u32) {
        if self.preview.task != id {
            // the wisp is asked about a task's preview when it's first looked at, and that one starts clean
            self.pages.clear();
            return;
        }
        if self.preview.nth == nth {
            return;
        }
        let next = self.pages.iter().position(|(p, _)| p.nth == nth).map(|i| self.pages.swap_remove(i));
        let (p, w): (Preview, Option<Web>) = next.unwrap_or_else(|| (self.fresh_preview(id, nth), None));
        let was = (std::mem::replace(&mut self.preview, p), std::mem::replace(&mut self.web, w));
        self.pages.push(was);
        self.aim();
    }

    /// One nobody has looked at yet, on the page it was left on.
    pub fn fresh_preview(&self, id: &str, nth: u32) -> Preview {
        let kept = self.more_tabs(id).iter().find(|m| m.tab == Tab::Preview && m.nth == nth);
        Preview::of(id, nth, kept.and_then(|m| m.port), kept.map_or_else(String::new, |m| m.path.clone()))
    }

    /// Where a further preview is now, for the next time.
    pub fn note_page(&mut self) {
        let (nth, port, path) = (self.preview.nth, self.preview.own, self.preview.path.clone());
        let Some(m) = self.more.get_mut(&self.preview.task).and_then(|l| l.iter_mut().find(|m| m.tab == Tab::Preview && m.nth == nth))
        else {
            return;
        };
        if m.port != port || m.path != path {
            (m.port, m.path) = (port, path);
            self.keep();
        }
    }

    /// For the next window. A task that's gone takes its tabs with it.
    pub fn kept_more(&self) -> Value {
        let one = |m: &More| json!([if m.tab == Tab::Shell { "shell" } else { "preview" }, m.nth, m.port, m.path]);
        let of = self.more.iter().filter(|(id, l)| !l.is_empty() && (!self.loaded || self.task(id).is_some()));
        Value::Object(of.map(|(id, l)| (id.clone(), l.iter().map(one).collect())).collect())
    }

    pub fn take_more(&mut self, v: &Value) {
        let one = |x: &Value| {
            let tab = match x.get(0)?.as_str()? {
                "shell" => Tab::Shell,
                "preview" => Tab::Preview,
                _ => return None,
            };
            let nth = u32::try_from(x.get(1)?.as_u64()?).ok().filter(|n| (1..MOST).contains(n))?;
            let port = x.get(2).and_then(Value::as_u64).and_then(|p| u16::try_from(p).ok()).filter(|p| *p > 0);
            Some(More { tab, nth, port, path: x.get(3).and_then(Value::as_str).unwrap_or_default().to_owned() })
        };
        let all = v.as_object().into_iter().flatten();
        self.more = all.map(|(id, l)| (id.clone(), l.as_array().into_iter().flatten().filter_map(one).collect())).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at_task() -> App {
        let mut a = App::at("http://127.0.0.1:9");
        a.tasks.rows.insert("t".to_owned(), json!({ "id": "t", "state": "review" }));
        a.page = Page::Task("t".to_owned());
        a
    }

    #[test]
    fn a_tab_added_opens_and_its_x_goes_back_to_the_first() {
        let mut a = at_task();
        a.open_more(Tab::Shell);
        a.open_more(Tab::Shell);
        assert_eq!((a.panel.tab, a.panel.nth), (Some(Tab::Shell), 2));
        a.close_more(Tab::Shell, 1);
        assert_eq!((a.panel.nth, a.more_tabs("t").len()), (2, 1), "another's x leaves you where you are");
        a.open_more(Tab::Shell);
        assert_eq!(a.panel.nth, 1, "the number that came free");
        a.close_more(Tab::Shell, 1);
        assert_eq!((a.panel.tab, a.panel.nth), (Some(Tab::Shell), 0));
        assert_eq!((id_of("t", 0), id_of("t", 1), name(Tab::Preview, 1)), ("t".into(), "t~2".into(), "Preview 2".into()));
    }

    #[test]
    fn each_preview_keeps_its_own_page() {
        let mut a = at_task();
        a.show(Some(Tab::Preview));
        a.preview.path = "/one".to_owned();
        a.open_more(Tab::Preview);
        assert_eq!((a.preview.nth, a.preview.path.as_str()), (1, ""));
        (a.preview.path, a.preview.own) = ("/two".to_owned(), Some(5174));
        a.note_page();
        a.show(Some(Tab::Preview));
        assert_eq!((a.preview.nth, a.preview.path.as_str()), (0, "/one"));
        a.show_nth(Tab::Preview, 1);
        assert_eq!(a.preview.path, "/two");
        // the next window has them, each where it was
        let mut b = at_task();
        b.take_more(&a.kept_more());
        assert_eq!(b.more, a.more);
        assert_eq!((b.fresh_preview("t", 1).own, b.fresh_preview("t", 1).want), (Some(5174), "/two".to_owned()));
    }
}
