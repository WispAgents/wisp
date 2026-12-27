//! The panel in two (ADR-0284): a tab let go at the panel's edge gets a half of its own, with its own tabs. The half
//! you're in is `panel.tab`; what the other one shows stands here, with which tabs are where. Kept for each task.

use serde_json::{Value, json};

use wisp_view::model::s;

use crate::panel::Tab;
use crate::state::{App, Page};
use crate::ui::panel::places;

/// The least a half takes across, for lines of code to be read.
pub const LEAST: f32 = 320.0;

/// Something a half can show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spot {
    pub tab: Tab,
    /// which shell, preview or file
    pub nth: u32,
    /// which app, or which plugin's tab
    pub app: String,
}

const KINDS: [(Tab, &str); 11] = [
    (Tab::Review, "review"),
    (Tab::Preview, "preview"),
    (Tab::Shell, "shell"),
    (Tab::Side, "side"),
    (Tab::Notes, "notes"),
    (Tab::Uses, "uses"),
    (Tab::Watch, "watch"),
    (Tab::App, "app"),
    (Tab::Piece, "piece"),
    (Tab::File, "file"),
    (Tab::Files, "files"),
];

/// What this window's file calls a tab of this kind.
#[must_use]
pub fn kind(tab: Tab) -> &'static str {
    KINDS.iter().find(|k| k.0 == tab).map_or("", |k| k.1)
}

#[must_use]
pub fn of_kind(kind: &str) -> Option<Tab> {
    KINDS.iter().find(|k| k.1 == kind).map(|k| k.0)
}

impl Spot {
    #[must_use]
    pub fn key(&self) -> String {
        match (self.tab, self.nth) {
            (Tab::App, _) => format!("tab-app-{}", self.app),
            (Tab::Piece, _) => format!("tab-piece-{}", self.app),
            (Tab::File, n) => format!("tab-file-{n}"),
            (t, 0) => format!("tab-{}", kind(t)),
            (t, n) => format!("tab-{}-{}", kind(t), n + 1),
        }
    }

    fn kept(&self) -> Value {
        json!([kind(self.tab), self.nth, self.app])
    }

    fn of(v: &Value) -> Option<Self> {
        Some(Self {
            tab: of_kind(v.get(0)?.as_str()?)?,
            nth: u32::try_from(v.get(1)?.as_u64()?).ok()?,
            app: v.get(2).and_then(Value::as_str).unwrap_or_default().to_owned(),
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Split {
    /// what the half you aren't in shows
    pub other: Spot,
    /// you're in the second one: the lower, or the right one
    pub second: bool,
    /// the second one's tabs, by key
    pub keys: Vec<String>,
    /// side by side, not one over the other
    pub across: bool,
    /// the first one's part of the panel
    pub share: f32,
}

/// How a task's panel is laid out.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    /// its tabs in the order you gave them, by key; empty, their own
    pub order: Vec<String>,
    /// its panel was open when you left it; none, you haven't been there
    pub open: Option<bool>,
    /// what it showed last
    pub at: Option<Spot>,
    /// the side discussion it was on, empty for one not started yet
    pub side: Option<String>,
    pub split: Option<Split>,
}

/// Where a tab in hand would go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Land {
    /// a half of its own
    Edge { second: bool, across: bool },
    /// with the tabs of this half
    Into(bool),
    /// beside this tab
    By { key: String, after: bool },
}

/// Where a point of an undivided panel puts a tab: its middle nowhere, so letting go there changes nothing.
#[must_use]
pub fn edge(x: f32, y: f32, across: bool) -> Option<Land> {
    match () {
        () if across && x < 0.3 => Some(Land::Edge { second: false, across: true }),
        () if across && x > 0.7 => Some(Land::Edge { second: true, across: true }),
        () if y < 0.3 => Some(Land::Edge { second: false, across: false }),
        () if y > 0.7 => Some(Land::Edge { second: true, across: false }),
        () => None,
    }
}

/// The nearest of `all` to where `gone` was that stays: the one before it, else the one after.
fn near<'a>(all: &'a [Spot], gone: &str, stays: impl Fn(&Spot) -> bool) -> Option<&'a Spot> {
    let at = all.iter().position(|x| x.key() == gone).unwrap_or(0);
    all[..at].iter().rev().chain(all.get(at..).unwrap_or_default()).find(|x| x.key() != gone && stays(x))
}

impl App {
    /// What the half you're in shows.
    #[must_use]
    pub fn spot(&self) -> Option<Spot> {
        let tab = self.panel.tab?;
        Some(Spot { tab, nth: self.panel.nth, app: self.panel.whose(tab) })
    }

    pub(crate) fn layout(&self) -> Option<&Layout> {
        self.layouts.get(self.page_task()?)
    }

    pub(crate) fn layout_mut(&mut self) -> Option<&mut Layout> {
        let Page::Task(id) = &self.page else { return None };
        Some(self.layouts.entry(id.clone()).or_default())
    }

    /// The open task's panel is in two. A phone has one page at a time.
    #[must_use]
    pub fn split(&self) -> Option<&Split> {
        if self.narrow.get() { None } else { self.layout()?.split.as_ref() }
    }

    fn split_mut(&mut self) -> Option<&mut Split> {
        if self.narrow.get() { None } else { self.layout_mut()?.split.as_mut() }
    }

    /// What this half shows; an undivided panel is the first.
    #[must_use]
    pub fn in_half(&self, second: bool) -> Option<Spot> {
        let now = self.spot()?;
        match self.split() {
            Some(x) if x.second != second => Some(x.other.clone()),
            None if second => None,
            _ => Some(now),
        }
    }

    /// Both halves, yours first.
    pub fn shown_spots(&self) -> impl Iterator<Item = Spot> + use<> {
        let now = self.spot();
        let other = now.as_ref().and_then(|_| self.split().map(|x| x.other.clone()));
        now.into_iter().chain(other)
    }

    /// It's on the screen, in either half or in a place of its own.
    #[must_use]
    pub fn in_sight(&self, tab: Tab) -> bool {
        self.in_panel(tab) || self.out_nth(tab).is_some()
    }

    fn in_panel(&self, tab: Tab) -> bool {
        self.panel.tab == Some(tab) || self.panel.tab.is_some() && self.split().is_some_and(|x| x.other.tab == tab)
    }

    /// The half that shows this one.
    #[must_use]
    pub fn half_of(&self, tab: Tab, nth: u32) -> bool {
        self.split().is_some_and(|x| x.second != (x.other.tab == tab && x.other.nth == nth))
    }

    fn spots(&self) -> Vec<Spot> {
        let Some(id) = self.page_task() else { return Vec::new() };
        places(self, id, self.narrow.get()).into_iter().map(|p| p.spot).collect()
    }

    fn put(&mut self, to: Spot) {
        match to.tab {
            Tab::App => self.panel.app = to.app,
            Tab::Piece => self.panel.piece = to.app,
            _ => {}
        }
        (self.panel.tab, self.panel.nth) = (Some(to.tab), to.nth);
    }

    /// Before the panel turns to this: when it's a tab of the other half, that's the half you're in from here on. One
    /// that wasn't there before joins the tabs of the half you're in.
    pub(crate) fn turn_halves(&mut self, to: &Spot) {
        let (key, was) = (to.key(), self.spot().or_else(|| self.layout()?.at.clone()));
        let known = self.split().is_none() || self.spots().contains(to);
        let Some(x) = self.split_mut() else { return };
        if !known && !x.keys.contains(&key) && x.second {
            x.keys.push(key.clone());
        }
        let into = x.keys.contains(&key);
        if into != x.second {
            x.second = into;
            if let Some(was) = was {
                x.other = was;
            }
        }
    }

    /// A tab just made goes with the half you're in; a further preview with the first one, of which one is seen at a time.
    pub(crate) fn join(&mut self, new: &Spot) {
        let Some(x) = self.split_mut() else { return };
        let second = if new.tab == Tab::Preview { x.keys.iter().any(|k| k == "tab-preview") } else { x.second };
        if second {
            x.keys.push(new.key());
        }
    }

    /// You're in this half now.
    pub fn face(&mut self, second: bool) {
        let Some(now) = self.spot() else { return };
        let Some(x) = self.split_mut().filter(|x| x.second != second) else { return };
        x.second = second;
        let to = std::mem::replace(&mut x.other, now);
        self.put(to);
        self.settle_panel();
        self.keep();
    }

    /// The files and shells on the screen are at hand, the ones you're in first.
    pub(crate) fn settle_panel(&mut self) {
        self.settle_files();
        self.settle_shells();
    }

    /// It can be shown: a file, a shell or a page that was closed can't.
    fn is_there(&self, x: &Spot) -> bool {
        match x.tab {
            Tab::File => self.path_of(x.nth).is_some(),
            Tab::Shell | Tab::Preview if x.nth > 0 => {
                self.page_task().is_some_and(|id| self.more_tabs(id).iter().any(|m| m.tab == x.tab && m.nth == x.nth))
            }
            Tab::Watch => self.watched().is_some(),
            Tab::Piece => !self.loaded || self.pieces_in(crate::bits::BESIDE).any(|u| s(u, "id") == x.app),
            _ => true,
        }
    }

    /// A tab went: what's left is laid out again, and a half with nothing in it goes too.
    pub(crate) fn tidy_panel(&mut self) {
        let Some(now) = self.spot() else { return };
        let all = self.spots();
        let Some(x) = self.split().cloned() else {
            if !self.is_there(&now) {
                self.put(Spot { tab: Tab::Review, nth: 0, app: String::new() });
                self.settle_panel();
            }
            return;
        };
        let of = |second: bool| all.iter().find(|s| x.keys.contains(&s.key()) == second).cloned();
        let (mine, theirs) = (of(x.second), of(!x.second));
        let good = |s: &Spot, second: bool| self.is_there(s) && x.keys.contains(&s.key()) == second && all.contains(s);
        let to = if good(&now, x.second) { Some(now.clone()) } else { mine };
        let other = if good(&x.other, !x.second) { Some(x.other.clone()) } else { theirs };
        let Some(split) = self.layout_mut() else { return };
        let one = match (&to, other) {
            (Some(_), Some(o)) => {
                if let Some(x) = &mut split.split {
                    x.other = o;
                }
                to
            }
            (one, other) => {
                split.split = None;
                one.clone().or(other)
            }
        };
        self.put(one.unwrap_or(now));
        self.settle_panel();
    }

    /// The tab's nearest neighbour takes its place, when it's the one you're on.
    pub(crate) fn step_off(&mut self, gone: &Spot) {
        if self.spot().as_ref() != Some(gone) {
            return;
        }
        let key = gone.key();
        let (all, split) = (self.spots(), self.split().cloned());
        let same = |s: &Spot| split.as_ref().is_none_or(|x| x.keys.contains(&s.key()) == x.second);
        if let Some(to) = near(&all, &key, same).cloned() {
            self.put(to);
        }
    }

    /// A tab went to stand among the tasks: the half that showed it turns to another, and goes when it had no other.
    pub(crate) fn leave_half(&mut self, gone: &Spot) {
        let Some(second) = [false, true].into_iter().find(|x| self.in_half(*x).as_ref() == Some(gone)) else { return };
        let Some(split) = self.split().cloned() else { return self.show(None) };
        self.face(second);
        self.step_off(gone);
        if self.spot().as_ref() == Some(gone) {
            if let Some(other) = self.in_half(!second) {
                self.put(other);
            }
            self.join_halves();
        } else {
            self.settle_panel();
            self.face(split.second);
        }
    }

    /// Puts a tab somewhere else: another half, a half of its own, or another place among the tabs.
    pub fn land_tab(&mut self, held: &Spot, to: &Land) {
        let (all, Some(now)) = (self.spots(), self.spot()) else { return };
        // there's one page of each of these: they're never seen two at a time, so they go together
        let group = |s: &Spot| s == held || s.tab == held.tab && matches!(s.tab, Tab::Preview | Tab::App | Tab::Piece);
        let first = held.key();
        match to {
            Land::Edge { second, across } => {
                let other = if group(&now) { near(&all, &first, |s| !group(s)).cloned() } else { Some(now) };
                let Some(other) = other.filter(|_| self.split().is_none()) else { return };
                let keys = all.iter().filter(|s| group(s) == *second).map(Spot::key).collect();
                if let Some(x) = self.layout_mut() {
                    x.split = Some(Split { other, second: *second, keys, across: *across, share: 0.5 });
                }
                self.panel.both |= *across;
                self.put(held.clone());
            }
            Land::Into(second) => {
                let Some(x) = self.split_mut() else { return };
                let from = x.keys.contains(&first);
                if from != *second {
                    let theirs = if x.second == from { now } else { x.other.clone() };
                    let keys = x.keys.clone();
                    let stays = |s: &Spot| keys.contains(&s.key()) == from && !group(s);
                    let left = if group(&theirs) { near(&all, &first, stays).cloned() } else { Some(theirs) };
                    let moved = all.iter().filter(|s| group(s)).map(Spot::key);
                    if *second {
                        x.keys.extend(moved);
                    } else {
                        x.keys.retain(|k| !moved.clone().any(|m| m == *k));
                    }
                    x.second = *second;
                    match left {
                        Some(left) => x.other = left,
                        None => self.join_halves(),
                    }
                    self.put(held.clone());
                }
            }
            Land::By { key, after } => {
                if let Some(x) = self.split() {
                    let half = x.keys.contains(key);
                    self.land_tab(held, &Land::Into(half));
                }
                let mut keys: Vec<String> = all.iter().map(Spot::key).filter(|k| *k != first).collect();
                let Some(at) = keys.iter().position(|k| k == key) else { return };
                keys.insert(at + usize::from(*after), first);
                if let Some(x) = self.layout_mut() {
                    x.order = keys;
                }
            }
        }
        self.panel.seen = Value::Null;
        self.settle_panel();
        self.read_panel();
        self.keep();
    }

    /// One panel again, with every tab, on what you were in.
    pub fn join_halves(&mut self) {
        if let Some(x) = self.layout_mut() {
            x.split = None;
        }
        self.settle_panel();
        self.keep();
    }

    /// Side by side, or one over the other.
    pub fn turn_across(&mut self) {
        if let Some(x) = self.split_mut() {
            x.across = !x.across;
            self.panel.both |= self.split().is_some_and(|x| x.across);
        }
        self.keep();
    }

    pub fn share_halves(&mut self, share: f32) {
        if let Some(x) = self.split_mut() {
            x.share = share.clamp(0.2, 0.8);
        }
    }

    /// What it shows as you leave it, for when you're back.
    pub(crate) fn note_layout(&mut self) {
        let now = self.noted();
        if let Some(x) = self.layout_mut() {
            *x = now;
        }
    }

    fn noted(&self) -> Layout {
        let was = self.layout().cloned().unwrap_or_default();
        let side = match &self.beside {
            _ if self.panel.fresh => Some(String::new()),
            Some(b) => Some(b.t.task.clone()),
            None => was.side,
        };
        Layout { open: Some(self.panel.tab.is_some()), at: self.spot().or(was.at), side, ..was }
    }

    /// What this task's panel comes back on.
    pub(crate) fn last_spot(&self) -> Option<Spot> {
        self.layout()?.at.clone().filter(|at| self.is_there(at) && self.out(at.tab, at.nth).is_none())
    }

    /// The panel of the task you came to: open or not and on the tab you left it on. One you haven't been to yet has it
    /// as it was where you came from.
    pub(crate) fn come_layout(&mut self) {
        match self.layout().and_then(|x| x.open) {
            Some(false) => (self.panel.tab, self.panel.wide) = (None, false),
            Some(true) if self.panel.tab.is_none() => self.panel.tab = Some(Tab::Review),
            _ => {}
        }
        self.take_layout();
        if self.in_sight(Tab::Preview) {
            self.take_page(self.panel.nth);
        }
        self.read_panel();
    }

    /// The open panel turns to what this task's was on.
    pub(crate) fn take_layout(&mut self) {
        let Some(now) = self.spot() else { return };
        match self.last_spot() {
            Some(at) => self.put(at),
            None if !self.is_there(&now) => self.put(Spot { tab: Tab::Review, nth: 0, app: String::new() }),
            None => {}
        }
        if self.in_sight(Tab::Side) {
            let mine = self.split().is_some_and(|x| x.second);
            self.open_sides();
            self.face(mine);
        }
        self.settle_panel();
    }

    /// For the next window. A task that's gone takes its layout with it.
    pub fn kept_layouts(&self) -> Value {
        let one = |x: &Layout| {
            let split = x.split.as_ref().map(|s| json!([s.other.kept(), s.second, s.keys, s.across, s.share]));
            json!({ "order": x.order, "at": x.at.as_ref().map(Spot::kept), "split": split, "open": x.open, "side": x.side })
        };
        // the window may go with the task still open
        let mut all = self.layouts.clone();
        if let Some(id) = self.page_task() {
            all.insert(id.to_owned(), self.noted());
        }
        let of = all.iter().filter(|(id, _)| !self.loaded || self.task(id).is_some());
        Value::Object(of.map(|(id, x)| (id.clone(), one(x))).collect())
    }

    pub fn take_layouts(&mut self, v: &Value) {
        let words = |v: Option<&Value>| -> Vec<String> {
            v.and_then(Value::as_array).into_iter().flatten().filter_map(|k| k.as_str().map(str::to_owned)).collect()
        };
        #[allow(clippy::cast_possible_truncation)] // a part of one
        let split = |v: &Value| {
            Some(Split {
                other: Spot::of(v.get(0)?)?,
                second: v.get(1)?.as_bool()?,
                keys: words(v.get(2)),
                across: v.get(3)?.as_bool()?,
                share: (v.get(4)?.as_f64()? as f32).clamp(0.2, 0.8),
            })
        };
        let one = |v: &Value| {
            let at = v.get("at").and_then(Spot::of);
            // in two without what you were in there's no telling the halves apart
            let split = v.get("split").and_then(split).filter(|_| at.is_some());
            let side = v.get("side").and_then(Value::as_str).map(str::to_owned);
            Layout { order: words(v.get("order")), open: v.get("open").and_then(Value::as_bool), at, side, split }
        };
        self.layouts = v.as_object().into_iter().flatten().map(|(id, v)| (id.clone(), one(v))).collect();
        self.panel.both = self.layouts.values().any(|x| x.split.as_ref().is_some_and(|s| s.across));
    }
}

#[cfg(test)]
mod tests {
    use rune::{Env, Runtime};

    use super::*;
    use crate::link::{Link, News};

    fn row(id: &str) -> wisp_protocol::Row {
        let v = json!({ "id": id, "agent": "claude", "state": "review", "title": id, "body": { "cwd": "/w/app" }, "summary": {} });
        wisp_protocol::Row { e: "session".to_owned(), id: id.to_owned(), v }
    }

    fn open(wide: f32) -> Runtime<App> {
        let mut rt = Runtime::new(App::with(Link::offline()), crate::ui::view, (wide, 900.0), Env::default());
        rt.frame(0.02);
        rt.update(|s, _| {
            s.hear(vec![News::Snapshot("list".to_owned(), vec![row("t"), row("u")])]);
            s.go(Page::Task("t".to_owned()));
            s.show(Some(Tab::Review));
        });
        rest(&mut rt);
        rt
    }

    /// The same panel in a window this wide.
    fn again(rt: &Runtime<App>, wide: f32) -> Runtime<App> {
        let mut to = open(wide);
        let (layouts, more) = (rt.state.layouts.clone(), rt.state.more.clone());
        to.update(|s, _| {
            (s.layouts, s.more) = (layouts, more);
            s.panel.both = true;
            s.tidy_panel();
        });
        rest(&mut to);
        to
    }

    fn rest(rt: &mut Runtime<App>) {
        for _ in 0..30 {
            rt.frame(0.02);
        }
    }

    fn spot(tab: Tab, nth: u32) -> Spot {
        Spot { tab, nth, app: String::new() }
    }

    fn at(rt: &Runtime<App>, key: &str) -> [f32; 4] {
        rt.elements().iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting).unwrap_or_else(|| panic!("no {key}")).rect
    }

    /// Takes a tab from the bar to that point of the window.
    fn drag(rt: &mut Runtime<App>, key: &str, to: (f32, f32)) {
        let r = at(rt, key);
        let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_move(x, y + 12.0);
        rt.frame(0.02);
        rt.pointer_move(to.0, to.1 - 4.0);
        rest(rt);
        rt.pointer_move(to.0, to.1);
        rest(rt);
        rt.pointer_up(to.0, to.1);
        rest(rt);
    }

    fn names(a: &App, second: bool) -> String {
        let of =
            places(a, a.page_task().unwrap(), false).into_iter().filter(|p| a.split().is_none_or(|x| x.keys.contains(&p.key) == second));
        of.map(|p| p.name).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn a_tab_let_go_at_the_bottom_gets_a_half_of_its_own_and_goes_back() {
        let _one = crate::ui::one_drag();
        let mut rt = open(1500.0);
        let half = at(&rt, "half");
        drag(&mut rt, "tab-shell", (half[0] + half[2] / 2.0, 800.0));
        let a = &rt.state;
        assert_eq!((names(a, false).as_str(), names(a, true).as_str()), ("Review Preview", "Shell"));
        assert_eq!((a.in_half(false), a.in_half(true)), (Some(spot(Tab::Review, 0)), Some(spot(Tab::Shell, 0))));
        assert!(at(&rt, "half-2")[1] > 300.0 && at(&rt, "screen-2")[3] > 200.0, "it's the lower half, with the shell in it");
        // let go over the other half's bar it's a tab there again, and an empty half goes
        let review = at(&rt, "tab-review");
        drag(&mut rt, "tab-shell", (review[0] + 2.0, review[1] + 10.0));
        let a = &rt.state;
        assert!(a.split().is_none() && a.panel.held.is_none());
        assert_eq!((names(a, false).as_str(), a.panel.tab), ("Shell Review Preview", Some(Tab::Shell)));
    }

    #[test]
    fn letting_go_in_the_middle_changes_nothing_and_the_right_edge_stands_them_side_by_side() {
        let _one = crate::ui::one_drag();
        let mut rt = open(1600.0);
        let half = at(&rt, "half");
        drag(&mut rt, "tab-shell", (half[0] + half[2] / 2.0, 450.0));
        assert!(rt.state.split().is_none() && rt.state.panel.tab == Some(Tab::Review));
        drag(&mut rt, "tab-shell", (half[0] + half[2] - 20.0, 450.0));
        assert!(rt.state.split().is_some_and(|x| x.across));
        let (one, two) = (at(&rt, "half"), at(&rt, "half-2"));
        assert!(one[2] >= LEAST && two[2] >= LEAST - 1.0 && two[0] >= one[0] + one[2] - 1.0, "{one:?} {two:?}");
        // the panel is as wide for the next task
        let w = at(&rt, "panel")[2];
        rt.update(|s, _| s.go(Page::Task("u".to_owned())));
        rest(&mut rt);
        assert!((at(&rt, "panel")[2] - w).abs() < 1.0);
        // a narrow window has no room for that: they stand one over the other
        let rt = again(&rt, 1100.0);
        assert!((at(&rt, "half-2")[0] - at(&rt, "half")[0]).abs() < 1.0);
    }

    #[test]
    fn each_file_has_a_tab_and_two_are_read_side_by_side() {
        let mut rt = open(1500.0);
        rt.update(|s, _| {
            s.edit_file("src/list.rs", 3);
            s.edit_file("web/list.rs", 0);
            s.edit_file("src/list.rs", 9);
        });
        rest(&mut rt);
        let a = &rt.state;
        assert_eq!(names(a, false), "Review Preview Shell src/list.rs web/list.rs", "two of a name say their folder");
        assert_eq!(a.panel.file.as_ref().map(|f| f.path.as_str()), Some("src/list.rs"));
        rt.update(|s, _| s.land_tab(&spot(Tab::File, 2), &Land::Edge { second: true, across: false }));
        rest(&mut rt);
        let of = |a: &App, second| a.file_in(second).map_or_default(|f| f.path.clone());
        assert_eq!((of(&rt.state, false), of(&rt.state, true)), ("src/list.rs".into(), "web/list.rs".into()));
        // the keys are for the half you're in
        assert_eq!(rt.state.panel.file.as_ref().map(|f| f.path.as_str()), Some("web/list.rs"));
        rt.update(|s, _| s.face(false));
        assert_eq!(rt.state.panel.file.as_ref().map(|f| f.path.as_str()), Some("src/list.rs"));
        // opened from the conversation it goes where you are; one that's open is gone to
        rt.update(|s, _| s.edit_file("web/list.rs", 1));
        assert!(rt.state.split().is_some_and(|x| x.second));
        rt.update(|s, _| s.close_more(Tab::File, 2));
        assert!(rt.state.split().is_none(), "its half had nothing else");
        assert_eq!(rt.state.panel.tab, Some(Tab::File));
        rt.update(|s, _| s.close_more(Tab::File, 1));
        assert!(rt.state.panel.file.is_none() && rt.state.panel.tab == Some(Tab::Shell), "the tab before it");
        // the window's Close is the file's while the caret is in one
        rt.update(|s, _| {
            s.edit_file("a.rs", 0);
            assert!(!s.shut_tab(Some("prompt")) && s.shut_tab(Some("editor")));
        });
        assert_eq!(names(&rt.state, false), "Review Preview Shell");
    }

    #[test]
    fn a_file_with_changes_is_asked_about_before_its_tab_goes() {
        let mut rt = open(1500.0);
        rt.update(|s, _| {
            s.edit_file("a.rs", 0);
            s.typed_in(false).unwrap().text = "mine".to_owned();
            s.edit_file("b.rs", 0);
            s.close_more(Tab::File, 1);
        });
        assert!(rt.state.sheet.is_some() && rt.state.opened("a.rs").is_some());
        // another task and back: what you wrote is still there
        rt.update(|s, _| {
            s.shut_sheet();
            s.go(Page::Task("u".to_owned()));
        });
        assert_eq!(rt.state.panel.tab, Some(Tab::Review), "that file isn't one of this task's");
        rt.update(|s, _| s.go(Page::Task("t".to_owned())));
        assert_eq!(rt.state.panel.tab, Some(Tab::File));
        assert_eq!(rt.state.opened("a.rs").map(|f| f.text.text.as_str()), Some("mine"));
    }

    #[test]
    fn each_task_keeps_its_panel_open_or_not_and_on_its_tab() {
        let mut rt = open(1500.0);
        let of = |id: &str| {
            let mut r = row(id);
            (r.v["parentId"], r.v["sideOf"]) = (json!("t"), json!({ "id": "t", "title": "t" }));
            r
        };
        let list = vec![row("t"), row("u"), row("v"), of("one"), of("two")];
        let go = |rt: &mut Runtime<App>, id: &str| {
            rt.update(|s, _| s.go(Page::Task(id.to_owned())));
            rest(rt);
            (rt.state.panel.tab, rt.state.beside.as_ref().map(|b| b.t.task.clone()))
        };
        rt.update(|s, _| {
            s.hear(vec![News::Snapshot("list".to_owned(), list.clone())]);
            s.open_sides();
        });
        let last = rt.state.beside.as_ref().unwrap().t.task.clone();
        let other = if last == "one" { "two" } else { "one" };
        rt.update(|s, _| s.open_beside(other));
        let side = (Some(Tab::Side), Some(other.to_owned()));
        assert_eq!(go(&mut rt, "u"), (Some(Tab::Review), None), "it has no discussion: its changes");
        assert_eq!(go(&mut rt, "t"), side, "the one you were in, not the last");
        go(&mut rt, "u");
        rt.update(|s, _| s.show(None));
        assert_eq!(go(&mut rt, "t"), side);
        assert_eq!(go(&mut rt, "u"), (None, None), "closed there");
        // by way of a page that is no task
        rt.update(|s, _| s.go(Page::New));
        assert_eq!(go(&mut rt, "t"), side);
        rt.update(|s, _| s.show(Some(Tab::Notes)));
        go(&mut rt, "u");
        assert_eq!(go(&mut rt, "t").0, Some(Tab::Notes));
        // one not started yet is there again, with its words
        rt.update(App::new_side);
        go(&mut rt, "u");
        assert_eq!(go(&mut rt, "t"), (Some(Tab::Side), None));
        assert!(rt.state.panel.fresh);

        // another window
        rt.update(|s, _| s.open_beside(other));
        go(&mut rt, "u");
        let (kept, again) = (rt.state.kept_layouts(), list.clone());
        let mut b = Runtime::new(App::with(Link::offline()), crate::ui::view, (1500.0, 900.0), Env::default());
        b.frame(0.02);
        b.update(|s, _| {
            s.take_layouts(&kept);
            s.hear(vec![News::Snapshot("list".to_owned(), list)]);
        });
        assert_eq!(go(&mut b, "u"), (None, None));
        assert_eq!(go(&mut b, "t"), side);
        // a page opened at the task's own address, before the list is there
        let mut c = Runtime::new(App::with(Link::offline()), crate::ui::view, (1500.0, 900.0), Env::default());
        c.frame(0.02);
        c.update(|s, _| s.take_layouts(&kept));
        assert_eq!(go(&mut c, "t"), (Some(Tab::Side), None));
        c.update(|s, _| {
            s.hear(vec![News::Snapshot("list".to_owned(), again)]);
        });
        assert_eq!((c.state.panel.tab, c.state.beside.as_ref().map(|b| b.t.task.clone())), side);
    }

    #[test]
    fn two_shells_run_side_by_side_and_previews_stay_together() {
        let mut rt = open(1500.0);
        rt.update(|s, _| {
            s.rooms = [Some(crate::term::Room { at: [0.0, 0.0, 500.0, 400.0], cell: (8.0, 18.0) }); 2];
            s.show(Some(Tab::Shell));
            s.open_more(Tab::Shell);
            s.land_tab(&spot(Tab::Shell, 1), &Land::Edge { second: true, across: false });
        });
        let nth = |t: &Option<crate::term::Term>| t.as_ref().map(|t| t.nth);
        rest(&mut rt);
        assert_eq!((nth(&rt.state.shell), nth(&rt.state.shell_by)), (Some(1), Some(0)));
        rt.update(|s, _| s.face(false));
        assert_eq!((nth(&rt.state.shell), nth(&rt.state.shell_by)), (Some(0), Some(1)));
        rt.update(|s, _| {
            s.join_halves();
            s.open_more(Tab::Preview);
            s.land_tab(&spot(Tab::Preview, 1), &Land::Edge { second: true, across: false });
        });
        assert_eq!(names(&rt.state, true), "Preview Preview 2");
        assert!(rt.state.shell_by.is_none(), "one shell is seen");
    }

    #[test]
    fn a_task_keeps_its_layout_and_the_next_window_has_it_too() {
        let mut rt = open(1500.0);
        rt.update(|s, _| {
            s.show(Some(Tab::Files));
            s.edit_file("a.rs", 0);
            s.land_tab(&spot(Tab::File, 1), &Land::Edge { second: true, across: false });
            s.share_halves(0.7);
        });
        let open = rt.state.kept_layouts();
        rt.update(|s, _| s.go(Page::Task("u".to_owned())));
        assert_eq!(open["t"], rt.state.kept_layouts()["t"], "a window closed on the task keeps as much");
        assert!(rt.state.split().is_none() && names(&rt.state, false) == "Review Preview Shell");
        let mut b = App::at("http://127.0.0.1:9");
        b.take_more(&rt.state.kept_more());
        b.take_layouts(&rt.state.kept_layouts());
        assert_eq!((&b.layouts["t"], &b.more["t"]), (&rt.state.layouts["t"], &rt.state.more["t"]));
        b.tasks.rows.insert("t".to_owned(), json!({ "id": "t" }));
        b.page = Page::Task("t".to_owned());
        b.toggle_panel();
        assert_eq!((b.in_half(false), b.in_half(true)), (Some(spot(Tab::Files, 0)), Some(spot(Tab::File, 1))));
        // nonsense in the file is no layout
        b.take_layouts(&json!({ "t": { "split": [["file"], 3] }, "u": 4 }));
        assert!(b.split().is_none());
    }

    #[test]
    fn a_phone_has_one_page_with_every_tab() {
        let mut rt = open(1500.0);
        rt.update(|s, _| s.land_tab(&spot(Tab::Shell, 0), &Land::Edge { second: true, across: false }));
        let mut rt = again(&rt, 390.0);
        assert!(rt.state.split().is_none() && !rt.elements().iter().any(|e| e.key.as_deref() == Some("half-2")));
        rt.update(|s, tx| {
            s.show(Some(Tab::Review));
            s.add_thing("shell", tx);
        });
        assert_eq!(rt.state.spot(), Some(spot(Tab::Shell, 0)), "the first shell, not a second");
        rt = again(&rt, 1500.0);
        assert!(rt.state.split().is_some(), "back in two with the room");
    }
}
