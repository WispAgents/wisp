//! The panel's further tabs (ADR-0241): a task's second shell or preview, and those after it. The first of each is
//! always there; these come from the + and go with their ×. The wisp knows them as `<task>~2`, `<task>~3`… A file you
//! open is one too, and so are Files, Notes and Resources once you ask for them (ADR-0284).

use serde_json::{Value, json};

use crate::halves::{Spot, kind, of_kind};
use crate::link::For;
use crate::panel::Tab;
use crate::preview::Preview;
use crate::state::{App, Page};
use crate::web::Web;

/// How many of one kind a task has at most: each is a program or a page kept open.
const MOST: u32 = 9;

/// As many files as a bar and its list can tell apart.
const FILES: u32 = 40;

/// One more tab of a task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct More {
    pub tab: Tab,
    /// which of its kind, after the first, which is 0
    pub nth: u32,
    /// a preview of another server than the task's: its port there
    pub port: Option<u16>,
    /// the page it was on, or the file it is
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
    (1..if tab == Tab::File { FILES } else { MOST }).find(|n| !list.iter().any(|m| m.tab == tab && m.nth == *n))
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
        let shown = self.shown_spots().find(|x| x.tab == tab).map(|x| x.nth);
        let mine = self.tiles.part.as_deref().and_then(crate::tiles::part_of).is_some_and(|x| x.1.tab == tab);
        shown.filter(|_| !mine).or_else(|| self.out_nth(tab)).unwrap_or(0)
    }

    /// The file that tab is.
    #[must_use]
    pub fn path_of(&self, nth: u32) -> Option<&str> {
        self.more_tabs(self.page_task()?).iter().find(|m| m.tab == Tab::File && m.nth == nth).map(|m| m.path.as_str())
    }

    /// The tab of a file: the one it has, or a new one.
    pub(crate) fn tab_of(&mut self, path: &str) -> Option<u32> {
        let Page::Task(id) = self.page.clone() else { return None };
        let list = self.more.entry(id).or_default();
        if let Some(m) = list.iter().find(|m| m.tab == Tab::File && m.path == path) {
            return Some(m.nth);
        }
        let Some(nth) = free(list, Tab::File) else {
            self.say(format!("{} files at once is the most: close one first", FILES - 1));
            return None;
        };
        list.push(More { tab: Tab::File, nth, port: None, path: path.to_owned() });
        self.join(&Spot { tab: Tab::File, nth, app: String::new() });
        Some(nth)
    }

    /// Files, Notes and Resources have a tab from when you first ask for them.
    pub(crate) fn ask_for(&mut self, tab: Tab) {
        let Page::Task(id) = self.page.clone() else { return };
        if self.narrow.get() || !matches!(tab, Tab::Files | Tab::Notes | Tab::Uses) {
            return;
        }
        let list = self.more.entry(id).or_default();
        if !list.iter().any(|m| m.tab == tab) {
            list.push(More { tab, nth: 0, port: None, path: String::new() });
            self.keep();
        }
    }

    /// One more shell or preview beside the task, open at once.
    pub fn open_more(&mut self, tab: Tab) {
        let Page::Task(id) = self.page.clone() else { return };
        let list = self.more.entry(id).or_default();
        let Some(nth) = free(list, tab) else {
            return self.say(format!("{MOST} at once is the most: close one first"));
        };
        list.push(More { tab, nth, port: None, path: String::new() });
        self.join(&Spot { tab, nth, app: String::new() });
        self.show_nth(tab, nth);
        self.keep();
    }

    /// Closes one of them: its shell ends, its page goes, its file is saved first if you want. The one that was open gives
    /// way to the tab beside it.
    pub fn close_more(&mut self, tab: Tab, nth: u32) {
        let Page::Task(id) = self.page.clone() else { return };
        let gone = Spot { tab, nth, app: String::new() };
        if tab == Tab::File
            && let Some(path) = self.path_of(nth).map(str::to_owned)
        {
            if self.opened(&path).is_some_and(crate::files::Opened::changed) {
                return self.save_first(&path, move |s| s.close_more(tab, nth));
            }
            self.shut_file(&path);
        }
        self.step_off(&gone);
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
        if tab == Tab::Preview {
            self.pages.retain(|(p, _)| p.nth != nth);
            if self.preview.task == id && self.preview.nth == nth {
                (self.preview, self.web) = (Preview::default(), None);
            }
        } else if tab == Tab::Shell {
            self.tiles.shells.remove(&crate::tiles::part_id(&id, &gone));
            for x in [&mut self.shell, &mut self.shell_by] {
                x.take_if(|t| t.task == id && t.nth == nth);
            }
        }
        self.check_tiles();
        self.tidy_panel();
        self.panel.seen = Value::Null;
        self.settle_panel();
        self.read_panel();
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
        let one = |m: &More| json!([kind(m.tab), m.nth, m.port, m.path]);
        let of = self.more.iter().filter(|(id, l)| !l.is_empty() && (!self.loaded || self.task(id).is_some()));
        Value::Object(of.map(|(id, l)| (id.clone(), l.iter().map(one).collect())).collect())
    }

    pub fn take_more(&mut self, v: &Value) {
        let one = |x: &Value| {
            let tab = of_kind(x.get(0)?.as_str()?)?;
            let may = match tab {
                Tab::Shell | Tab::Preview => 1..MOST,
                Tab::File => 1..FILES,
                Tab::Files | Tab::Notes | Tab::Uses => 0..1,
                _ => return None,
            };
            let nth = u32::try_from(x.get(1)?.as_u64()?).ok().filter(|n| may.contains(n))?;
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
    fn a_tab_added_opens_and_its_x_goes_to_the_one_beside_it() {
        let mut a = at_task();
        a.open_more(Tab::Shell);
        a.open_more(Tab::Shell);
        assert_eq!((a.panel.tab, a.panel.nth), (Some(Tab::Shell), 2));
        a.close_more(Tab::Shell, 1);
        assert_eq!((a.panel.nth, a.more_tabs("t").len()), (2, 1), "another's x leaves you where you are");
        a.open_more(Tab::Shell);
        assert_eq!(a.panel.nth, 1, "the number that came free");
        a.close_more(Tab::Shell, 1);
        assert_eq!((a.panel.tab, a.panel.nth), (Some(Tab::Shell), 2));
        a.close_more(Tab::Shell, 2);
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
