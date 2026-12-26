//! What you did with other agents before wisp, or beside it: each session by its project, and bringing them in.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::link::{For, Then};
use crate::settings::Part;
use crate::state::{App, Page, now_ms};

const DAY: i64 = 86_400_000;
/// What Home's line opens with ticked.
const RECENT: i64 = 30 * DAY;

/// Sessions whose folder is gone are together, under this.
pub const GONE: &str = "";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Old {
    pub agent: String,
    pub id: String,
    pub title: String,
    /// its project's folder; [`GONE`] when it isn't there any more
    pub root: String,
    pub at: i64,
    /// it's a task here
    pub here: bool,
}

#[derive(Debug, Default)]
pub struct Olds {
    /// None: not looked for yet
    pub list: Option<Vec<Old>>,
    /// the last 30 days are ticked
    pub recent: bool,
    /// the ones you ticked, or unticked
    pub turned: BTreeSet<String>,
    /// the projects shown whole
    pub open: BTreeSet<String>,
    pub agent: String,
    pub coming: Option<Coming>,
    /// how the last ones went
    pub said: String,
}

/// They come one after another, the newest first.
#[derive(Debug, Default)]
pub struct Coming {
    left: VecDeque<(String, String)>,
    pub all: usize,
    pub done: usize,
    lost: usize,
}

impl Olds {
    #[must_use]
    pub fn read(v: &Value) -> Vec<Old> {
        let one = |x: &Value| Old {
            agent: s(x, "harness").to_owned(),
            id: s(x, "id").to_owned(),
            title: s(x, "title").to_owned(),
            root: if x.get("gone") == Some(&Value::Bool(true)) { GONE } else { s(x, "root") }.to_owned(),
            at: x.get("updatedAt").and_then(Value::as_i64).unwrap_or(0),
            here: !s(x, "task").is_empty(),
        };
        v.as_array().into_iter().flatten().map(one).collect()
    }

    /// The first look opens the project worked in last.
    pub fn came(&mut self, v: &Value) {
        let first = self.list.is_none();
        self.list = Some(Self::read(v));
        if first && let Some(root) = self.by_project("").first().map(|x| x.0.to_owned()) {
            self.open.insert(root);
        }
    }

    pub fn every(&self) -> impl Iterator<Item = &Old> {
        self.list.iter().flatten()
    }

    #[must_use]
    pub fn ticked(&self, o: &Old) -> bool {
        let first = self.recent && o.root != GONE && now_ms() - o.at < RECENT;
        !o.here && first != self.turned.contains(&o.id)
    }

    pub fn turn(&mut self, id: &str) {
        if !self.turned.remove(id) {
            self.turned.insert(id.to_owned());
        }
    }

    /// The ones shown: a session by its words, or all of a project by its name, each project after the other as they
    /// were last worked in, and what has no folder any more last.
    #[must_use]
    pub fn by_project(&self, q: &str) -> Vec<(&str, Vec<&Old>)> {
        let q = q.trim().to_lowercase();
        let mut order: Vec<&str> = Vec::new();
        let mut by: BTreeMap<&str, Vec<&Old>> = BTreeMap::new();
        for o in self.every().filter(|o| self.agent.is_empty() || o.agent == self.agent) {
            let all = format!("{} {}", o.title, name(&o.root)).to_lowercase();
            if q.split(' ').all(|w| all.contains(w)) {
                by.entry(&o.root).or_insert_with(|| {
                    order.push(&o.root);
                    Vec::new()
                });
                by.entry(&o.root).or_default().push(o);
            }
        }
        order.sort_by_key(|r| *r == GONE);
        order.into_iter().filter_map(|r| by.remove(r).map(|l| (r, l))).collect()
    }
}

/// A project by its folder's name.
#[must_use]
pub fn name(root: &str) -> &str {
    if root == GONE { "Folders that are gone" } else { root.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or(root) }
}

impl App {
    pub fn ask_olds(&mut self) {
        self.read("olds", "runtime.pastSessions", json!({}));
    }

    /// Before the first task Home says what there is to bring in, so it's looked for.
    pub(crate) fn wonder_olds(&mut self) {
        if !self.no_tips && self.tasks.rows.is_empty() && !self.reads.contains_key("olds") {
            self.ask_olds();
        }
    }

    /// The list from Home's line: the last month's ticked.
    pub fn open_olds(&mut self) {
        (self.olds.recent, self.olds.turned) = (true, BTreeSet::new());
        self.go(Page::Settings(Part::Past));
    }

    /// Ticks these, or unticks them when any is.
    pub fn turn_olds(&mut self, ids: &[String]) {
        let list: Vec<Old> = self.olds.every().filter(|o| !o.here && ids.contains(&o.id)).cloned().collect();
        let on = list.iter().any(|o| self.olds.ticked(o));
        for o in &list {
            if self.olds.ticked(o) == on {
                self.olds.turn(&o.id);
            }
        }
    }

    pub fn bring_olds(&mut self) {
        if self.olds.coming.is_some() {
            return;
        }
        let left: VecDeque<(String, String)> =
            self.olds.every().filter(|o| self.olds.ticked(o)).map(|o| (o.agent.clone(), o.id.clone())).collect();
        if left.is_empty() {
            return;
        }
        self.olds.said.clear();
        self.olds.coming = Some(Coming { all: left.len(), left, ..Coming::default() });
        self.bring_next();
    }

    fn bring_next(&mut self) {
        let Some(c) = &mut self.olds.coming else { return };
        let Some((agent, id)) = c.left.pop_front() else {
            let (got, lost) = (c.done - c.lost, c.lost);
            self.olds.coming = None;
            (self.olds.recent, self.olds.turned) = (false, BTreeSet::new());
            self.olds.said = said(got, lost);
            self.ask_olds();
            return;
        };
        let came = id.clone();
        let then = Then::new(move |me: &mut Self, r: Result<Value, String>| {
            if let Some(c) = &mut me.olds.coming {
                c.done += 1;
                c.lost += usize::from(r.is_err());
            }
            if r.is_ok()
                && let Some(o) = me.olds.list.iter_mut().flatten().find(|o| o.id == came)
            {
                o.here = true;
            }
            me.bring_next();
        });
        self.link.cmd("runtime.adoptSession", json!({ "harness": agent, "id": id, "past": true }), For::Then(then));
    }
}

fn said(got: usize, lost: usize) -> String {
    let missed = match lost {
        0 => String::new(),
        1 => "1 couldn't be read. ".to_owned(),
        n => format!("{n} couldn't be read. "),
    };
    match got {
        0 => missed.trim_end().to_owned(),
        1 => format!("{missed}It's in. If it's from the last 7 days it's in your list, else in Settled."),
        n => format!("{missed}{n} are in. The last 7 days are in your list, older ones in Settled."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn olds() -> Olds {
        let now = now_ms();
        let v = json!([
            { "harness": "claude", "id": "a", "title": "Fix the cart", "root": "/code/shop", "updatedAt": now - DAY },
            { "harness": "codex", "id": "g", "title": "Old try", "root": "/tmp/x", "gone": true, "updatedAt": now - 2 * DAY },
            { "harness": "codex", "id": "b", "title": "Add a page", "root": "/code/site", "updatedAt": now - 3 * DAY },
            { "harness": "claude", "id": "c", "title": "Upgrade", "root": "/code/shop", "updatedAt": now - 40 * DAY },
            { "harness": "claude", "id": "d", "title": "Tax", "root": "/code/shop", "updatedAt": now - DAY, "task": "t1" },
        ]);
        Olds { list: Some(Olds::read(&v)), ..Olds::default() }
    }

    fn on(o: &Olds) -> Vec<&str> {
        o.every().filter(|x| o.ticked(x)).map(|x| x.id.as_str()).collect()
    }

    #[test]
    fn from_home_the_last_month_is_ticked_and_each_can_be_turned() {
        let mut o = olds();
        assert!(on(&o).is_empty(), "nothing from Settings");
        o.recent = true;
        assert_eq!(on(&o), ["a", "b"], "not one that's here, or whose folder is gone");
        o.turn("a");
        o.turn("c");
        assert_eq!(on(&o), ["b", "c"]);
        o.turn("a");
        assert_eq!(on(&o), ["a", "b", "c"]);
    }

    #[test]
    fn they_are_by_project_and_found_by_words() {
        let mut o = olds();
        let names = |o: &Olds, q: &str| o.by_project(q).iter().map(|(r, l)| (name(r).to_owned(), l.len())).collect::<Vec<_>>();
        let has = |x: &[(&str, usize)]| x.iter().map(|(a, n)| ((*a).to_owned(), *n)).collect::<Vec<_>>();
        assert_eq!(names(&o, ""), has(&[("shop", 3), ("site", 1), ("Folders that are gone", 1)]));
        assert_eq!(names(&o, "CART"), has(&[("shop", 1)]));
        assert_eq!(names(&o, "shop"), has(&[("shop", 3)]));
        o.agent = "codex".to_owned();
        assert_eq!(names(&o, ""), has(&[("site", 1), ("Folders that are gone", 1)]));
    }

    #[test]
    fn a_project_is_ticked_whole_and_they_come_one_by_one() {
        let mut a = App::with(crate::link::Link::offline());
        a.olds = olds();
        let shop = ["a", "c", "d"].map(str::to_owned);
        a.turn_olds(&shop);
        assert_eq!(on(&a.olds), ["a", "c"]);
        a.turn_olds(&shop);
        assert_eq!(on(&a.olds), [""; 0]);
        a.turn_olds(&shop);
        a.bring_olds();
        let c = a.olds.coming.as_ref().map(|c| (c.all, c.done, c.left.len()));
        assert_eq!(c, Some((2, 0, 1)));
        assert_eq!(said(2, 1), "1 couldn't be read. 2 are in. The last 7 days are in your list, older ones in Settled.");
    }
}
